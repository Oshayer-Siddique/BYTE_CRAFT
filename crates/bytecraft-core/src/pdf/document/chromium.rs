use super::super::{Operation, PdfError};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{self, Write},
    net::{Ipv4Addr, TcpStream},
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::Duration,
};
use tungstenite::{
    HandshakeError, Message, WebSocket,
    client::client_with_config,
    error::{Error, ProtocolError},
    protocol::WebSocketConfig,
};

const MAX_PDF_BYTES: usize = 128 * 1024 * 1024;

pub(in crate::pdf) fn render(
    operation: &Operation<'_>,
    executable: &Path,
    profile: &Path,
    html: &str,
    layout: &str,
    mermaid: Option<&str>,
    output: &Path,
) -> Result<(), PdfError> {
    let mut browser = Browser::launch(executable, profile)?;
    let check = || operation.check_active();
    let mut cdp = browser.connect(&check, profile, 1024 * 1024)?;
    cdp.open_tab()?;
    cdp.request("Emulation.setEmulatedMedia", json!({"media": "print"}))?;
    cdp.set_document(html)?;
    if let Some(source) = mermaid {
        cdp.evaluate(source, false)?;
    }
    if cdp.evaluate(layout, true)? != json!("ready") {
        return Err(PdfError::InvalidOutput("Document layout did not finish"));
    }

    let result = cdp.request(
        "Page.printToPDF",
        json!({
            "preferCSSPageSize": true,
            "printBackground": true,
            "displayHeaderFooter": false,
            "transferMode": "ReturnAsStream",
            "generateTaggedPDF": true
        }),
    )?;
    let stream = string(&result, "stream")?.to_owned();
    let mut file = File::create(output).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("Could not open temporary PDF: {error}"),
        )
    })?;
    let mut written = 0;
    loop {
        let chunk = cdp.request("IO.read", json!({"handle": stream, "size": 262144}))?;
        let data = string(&chunk, "data")?;
        if data.is_empty() && chunk["eof"] == true {
            break;
        }
        if chunk["base64Encoded"] != true {
            return Err(PdfError::InvalidOutput(
                "Browser returned a non-binary PDF stream",
            ));
        }
        let bytes = STANDARD.decode(data).map_err(io::Error::other)?;
        written += bytes.len();
        if written > MAX_PDF_BYTES || (bytes.is_empty() && chunk["eof"] != true) {
            return Err(PdfError::InvalidOutput(
                "Document PDF exceeds the output limit or is incomplete",
            ));
        }
        file.write_all(&bytes)?;
        if chunk["eof"] == true {
            break;
        }
    }
    file.flush()?;
    cdp.request("IO.close", json!({"handle": stream}))?;
    cdp.session = None;
    cdp.send("Browser.close", json!({}))?;
    Ok(())
}

pub(crate) struct CapturedSvg {
    pub natural_size: (u32, u32),
    pub png: Vec<u8>,
}

pub(crate) fn capture_svg(
    executable: &Path,
    input: &[u8],
    size: Option<(u32, u32)>,
    check: &dyn Fn() -> Result<(), PdfError>,
) -> Result<CapturedSvg, PdfError> {
    check()?;
    let profile = tempfile::Builder::new()
        .prefix("bytecraft-image-browser-")
        .tempdir()?;
    let mut browser = Browser::launch(executable, profile.path())?;
    let mut cdp = browser.connect(check, profile.path(), 96 * 1024 * 1024)?;
    cdp.open_tab()?;
    cdp.request("Network.enable", json!({}))?;
    cdp.request(
        "Network.setBlockedURLs",
        json!({"urls": ["http://*", "https://*", "file://*", "ftp://*"]}),
    )?;
    let encoded = STANDARD.encode(input);
    cdp.set_document(
        r#"<!doctype html><meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'">
        <style>html,body{margin:0;overflow:hidden}img{display:block;width:100vw;height:100vh;object-fit:contain}</style><img alt="">"#,
    )?;
    let prepare = format!(
        r##"(async()=>{{
      const bytes = Uint8Array.from(atob("{encoded}"), c => c.charCodeAt(0));
      const source = new TextDecoder("utf-8", {{fatal:true}}).decode(bytes);
      const documentSvg = new DOMParser().parseFromString(source, "image/svg+xml");
      const root = documentSvg.documentElement;
      if (root.localName !== "svg" || root.namespaceURI !== "http://www.w3.org/2000/svg" || documentSvg.querySelector("parsererror")) return null;
      for (const element of [root, ...root.querySelectorAll("*")]) {{
        if (["script", "foreignobject"].includes(element.localName.toLowerCase())) {{ element.remove(); continue; }}
        for (const attribute of [...element.attributes]) {{
          const name = attribute.localName.toLowerCase();
          const value = attribute.value.trim();
          if (name.startsWith("on")) element.removeAttributeNode(attribute);
          else if ((name === "href" || name === "src") && !value.startsWith("#") && !/^data:image\/(png|jpeg|gif|webp);base64,/i.test(value)) {{
            if (element.localName === "image") element.remove();
            else element.removeAttributeNode(attribute);
          }}
        }}
      }}
      const image = document.images[0];
      image.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(new XMLSerializer().serializeToString(root));
      await image.decode();
      return [image.naturalWidth, image.naturalHeight];
    }})()"##
    );
    let natural = cdp.evaluate(&prepare, true)?;
    let dimension = |value: &Value| {
        value
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
            .filter(|value| *value > 0)
            .ok_or(PdfError::InvalidInput(
                "Could not decode the SVG dimensions",
            ))
    };
    let natural_size = (dimension(&natural[0])?, dimension(&natural[1])?);
    let (width, height) = size.unwrap_or(natural_size);
    if width == 0
        || height == 0
        || width > 16_384
        || height > 16_384
        || u64::from(width) * u64::from(height) > 16_000_000
    {
        return Err(PdfError::InvalidInput(
            "SVG output must fit within 16 megapixels and 16,384 pixels per side",
        ));
    }
    cdp.request(
        "Emulation.setDeviceMetricsOverride",
        json!({
            "width": width, "height": height, "deviceScaleFactor": 1, "mobile": false
        }),
    )?;
    cdp.request(
        "Emulation.setDefaultBackgroundColorOverride",
        json!({
            "color": {"r": 0, "g": 0, "b": 0, "a": 0}
        }),
    )?;
    let result = cdp.request(
        "Page.captureScreenshot",
        json!({"format": "png", "captureBeyondViewport": false}),
    )?;
    let png = STANDARD
        .decode(string(&result, "data")?)
        .map_err(io::Error::other)?;
    cdp.session = None;
    cdp.send("Browser.close", json!({}))?;
    Ok(CapturedSvg { natural_size, png })
}

struct Browser(Child);

impl Browser {
    fn launch(executable: &Path, profile: &Path) -> Result<Self, PdfError> {
        let mut command = Command::new(executable);
        command
            .args([
                "--headless",
                "--disable-background-networking",
                "--disable-component-update",
                "--disable-default-apps",
                "--disable-extensions",
                "--disable-breakpad",
                "--no-first-run",
                "--no-default-browser-check",
                "--no-proxy-server",
                "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE localhost",
                "--remote-debugging-port=0",
                "--remote-debugging-address=127.0.0.1",
                "about:blank",
            ])
            .arg(format!("--user-data-dir={}", profile.display()))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        Ok(Self(command.spawn()?))
    }

    fn connect<'a>(
        &mut self,
        check: &'a dyn Fn() -> Result<(), PdfError>,
        profile: &Path,
        message_limit: usize,
    ) -> Result<Cdp<'a>, PdfError> {
        let endpoint = profile.join("DevToolsActivePort");
        loop {
            check()?;
            if self.0.try_wait()?.is_some() {
                return Err(PdfError::InvalidInput(
                    "Chromium could not start in headless mode. Check the browser installation.",
                ));
            }
            match fs::read_to_string(&endpoint) {
                Ok(value) => {
                    let mut lines = value.lines();
                    if let Some(port) = lines.next().and_then(|line| line.parse::<u16>().ok())
                        && let Some(path) = lines
                            .next()
                            .filter(|line| line.starts_with("/devtools/browser/"))
                        && let Some(socket) = connect_debugger(port, path, message_limit)?
                    {
                        return Ok(Cdp {
                            check,
                            socket,
                            next_id: 0,
                            session: None,
                        });
                    }
                }
                // Chromium may create the file before releasing its exclusive Windows handle.
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                #[cfg(windows)]
                Err(error) if error.raw_os_error() == Some(32) => {}
                Err(error) => {
                    return Err(io::Error::new(
                        error.kind(),
                        format!("Could not read the Chromium debugging endpoint: {error}"),
                    )
                    .into());
                }
            }
            thread::sleep(Duration::from_millis(25));
        }
    }
}

fn connect_debugger(
    port: u16,
    path: &str,
    message_limit: usize,
) -> io::Result<Option<WebSocket<TcpStream>>> {
    let socket = match TcpStream::connect_timeout(
        &(Ipv4Addr::LOCALHOST, port).into(),
        Duration::from_millis(500),
    ) {
        Ok(socket) => socket,
        Err(error) if startup_interrupted(&error) => return Ok(None),
        Err(error) => return Err(error),
    };
    socket.set_read_timeout(Some(Duration::from_secs(2)))?;
    socket.set_write_timeout(Some(Duration::from_secs(2)))?;
    let request = format!("ws://127.0.0.1:{port}{path}");
    let config = WebSocketConfig::default()
        .max_message_size(Some(message_limit))
        .max_frame_size(Some(message_limit));
    // Chromium can publish DevToolsActivePort before it can complete the upgrade.
    let socket = match client_with_config(request, socket, Some(config)) {
        Ok((socket, _)) => socket,
        Err(HandshakeError::Interrupted(_))
        | Err(HandshakeError::Failure(Error::Protocol(ProtocolError::HandshakeIncomplete))) => {
            return Ok(None);
        }
        Err(HandshakeError::Failure(Error::Io(error))) if startup_interrupted(&error) => {
            return Ok(None);
        }
        Err(error) => {
            return Err(io::Error::other(format!(
                "Chromium debugging handshake: {error}"
            )));
        }
    };
    socket
        .get_ref()
        .set_read_timeout(Some(Duration::from_millis(100)))?;
    Ok(Some(socket))
}

fn socket_idle(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
    ) || cfg!(windows) && error.raw_os_error() == Some(10060)
}

fn startup_interrupted(error: &io::Error) -> bool {
    socket_idle(error)
        || matches!(
            error.kind(),
            io::ErrorKind::ConnectionRefused
                | io::ErrorKind::ConnectionReset
                | io::ErrorKind::ConnectionAborted
                | io::ErrorKind::UnexpectedEof
        )
}

impl Drop for Browser {
    fn drop(&mut self) {
        for _ in 0..10 {
            if matches!(self.0.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Cdp<'a> {
    check: &'a dyn Fn() -> Result<(), PdfError>,
    socket: WebSocket<TcpStream>,
    next_id: u64,
    session: Option<String>,
}

impl Cdp<'_> {
    fn open_tab(&mut self) -> Result<(), PdfError> {
        let target = self.request("Target.createTarget", json!({"url": "about:blank"}))?;
        let target_id = string(&target, "targetId")?;
        let session = self.request(
            "Target.attachToTarget",
            json!({"targetId": target_id, "flatten": true}),
        )?;
        self.session = Some(string(&session, "sessionId")?.to_owned());
        Ok(())
    }

    fn set_document(&mut self, html: &str) -> Result<(), PdfError> {
        let tree = self.request("Page.getFrameTree", json!({}))?;
        let frame = string(&tree["frameTree"]["frame"], "id")?;
        self.request(
            "Page.setDocumentContent",
            json!({"frameId": frame, "html": html}),
        )?;
        Ok(())
    }

    fn send(&mut self, method: &str, params: Value) -> Result<u64, PdfError> {
        (self.check)()?;
        self.next_id += 1;
        let mut request = json!({"id": self.next_id, "method": method, "params": params});
        if let Some(session) = &self.session {
            request["sessionId"] = json!(session);
        }
        self.socket
            .send(Message::Text(request.to_string().into()))
            .map_err(|error| io::Error::other(format!("Document renderer {method}: {error}")))?;
        Ok(self.next_id)
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value, PdfError> {
        let id = self.send(method, params)?;
        loop {
            (self.check)()?;
            let text = match self.socket.read() {
                Ok(Message::Text(text)) => text,
                Ok(Message::Close(_)) => {
                    return Err(PdfError::InvalidOutput("Document renderer disconnected"));
                }
                Ok(_) => continue,
                Err(Error::Io(error)) if socket_idle(&error) => continue,
                Err(error) => {
                    return Err(
                        io::Error::other(format!("Document renderer {method}: {error}")).into(),
                    );
                }
            };
            let mut response: Value =
                serde_json::from_str(text.as_str()).map_err(io::Error::other)?;
            if response["id"].as_u64() != Some(id) {
                continue;
            }
            if let Some(error) = response["error"]["message"].as_str() {
                return Err(
                    io::Error::other(format!("Document renderer {method}: {error}")).into(),
                );
            }
            return Ok(response["result"].take());
        }
    }

    fn evaluate(&mut self, expression: &str, await_promise: bool) -> Result<Value, PdfError> {
        let mut reply = self.request(
            "Runtime.evaluate",
            json!({
                "expression": expression, "awaitPromise": await_promise, "returnByValue": true
            }),
        )?;
        if !reply["exceptionDetails"].is_null() {
            let detail = reply["exceptionDetails"]["exception"]["description"]
                .as_str()
                .and_then(|description| description.lines().next())
                .unwrap_or("Document renderer could not prepare this page");
            return Err(io::Error::other(detail.chars().take(300).collect::<String>()).into());
        }
        Ok(reply["result"]["value"].take())
    }
}

fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str, PdfError> {
    value[key].as_str().ok_or(PdfError::InvalidOutput(
        "Document renderer returned an incomplete response",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Read, net::TcpListener};

    #[test]
    fn retries_when_the_debugger_closes_during_startup() -> io::Result<()> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let attempt = thread::spawn(move || connect_debugger(port, "/devtools/browser/test", 1024));
        let (mut socket, _) = listener.accept()?;
        socket.set_read_timeout(Some(Duration::from_secs(2)))?;
        socket.read_exact(&mut [0; 4])?;
        drop(socket);
        assert!(
            attempt
                .join()
                .expect("debugger connection thread")?
                .is_none()
        );
        Ok(())
    }
}
