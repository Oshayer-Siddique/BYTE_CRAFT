(async () => {
  await document.fonts.ready;
  const original = document.getElementById("watermark")?.content.firstElementChild;
  for (const image of document.querySelectorAll(".watermark-image")) {
    image.src = original.getAttribute("src");
  }
  await Promise.all([...document.images].map((image) => image.decode()));
  const scale = 4 / 3;
  for (const page of document.querySelectorAll("section")) {
    const sheet = page.getBoundingClientRect();
    const left = sheet.left + Number(page.dataset.left) * scale;
    const top = sheet.top + Number(page.dataset.top) * scale;
    const right = left + Number(page.dataset.width) * scale;
    const bottom = top + Number(page.dataset.height) * scale;
    for (const stamp of page.querySelectorAll(".stamp")) {
      const box = stamp.getBoundingClientRect();
      if (box.left < left - 0.05 || box.top < top - 0.05 || box.right > right + 0.05 || box.bottom > bottom + 0.05) {
        throw new Error(`Content extends past page ${page.dataset.page}. Move it inward or make it smaller.`);
      }
    }
  }
  return "ready";
})()
