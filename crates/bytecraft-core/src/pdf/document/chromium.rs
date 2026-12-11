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
    Message, WebSocket, client::client_with_config, error::Error, protocol::WebSocketConfig,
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
    let mut cdp = browser.connect(operation, profile)?;
    let target = cdp.request("Target.createTarget", json!({"url": "about:blank"}))?;
    let target_id = string(&target, "targetId")?;
    let session = cdp.request(
        "Target.attachToTarget",
        json!({"targetId": target_id, "flatten": true}),
    )?;
    cdp.session = Some(string(&session, "sessionId")?.to_owned());
    cdp.request("Emulation.setEmulatedMedia", json!({"media": "print"}))?;
    let tree = cdp.request("Page.getFrameTree", json!({}))?;
    let frame = string(&tree["frameTree"]["frame"], "id")?;
    cdp.request(
        "Page.setDocumentContent",
        json!({"frameId": frame, "html": html}),
    )?;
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
        operation: &'a Operation<'a>,
        profile: &Path,
    ) -> Result<Cdp<'a>, PdfError> {
        let endpoint = profile.join("DevToolsActivePort");
        loop {
            operation.check_active()?;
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
                    {
                        let socket = TcpStream::connect_timeout(
                            &(Ipv4Addr::LOCALHOST, port).into(),
                            Duration::from_secs(2),
                        )?;
                        socket.set_read_timeout(Some(Duration::from_secs(2)))?;
                        socket.set_write_timeout(Some(Duration::from_secs(2)))?;
                        let request = format!("ws://127.0.0.1:{port}{path}");
                        let config = WebSocketConfig::default().max_message_size(Some(1024 * 1024));
                        let (socket, _) = client_with_config(request, socket, Some(config))
                            .map_err(io::Error::other)?;
                        socket
                            .get_ref()
                            .set_read_timeout(Some(Duration::from_millis(100)))?;
                        return Ok(Cdp {
                            operation,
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
    operation: &'a Operation<'a>,
    socket: WebSocket<TcpStream>,
    next_id: u64,
    session: Option<String>,
}

impl Cdp<'_> {
    fn send(&mut self, method: &str, params: Value) -> Result<u64, PdfError> {
        self.operation.check_active()?;
        self.next_id += 1;
        let mut request = json!({"id": self.next_id, "method": method, "params": params});
        if let Some(session) = &self.session {
            request["sessionId"] = json!(session);
        }
        self.socket
            .send(Message::Text(request.to_string().into()))
            .map_err(io::Error::other)?;
        Ok(self.next_id)
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value, PdfError> {
        let id = self.send(method, params)?;
        loop {
            self.operation.check_active()?;
            let text = match self.socket.read() {
                Ok(Message::Text(text)) => text,
                Ok(Message::Close(_)) => {
                    return Err(PdfError::InvalidOutput("Document renderer disconnected"));
                }
                Ok(_) => continue,
                Err(Error::Io(error))
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    continue;
                }
                Err(error) => return Err(io::Error::other(error).into()),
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
