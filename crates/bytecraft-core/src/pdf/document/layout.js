(async (pageWidth, pageHeight) => {
    const root = document.getElementById("bc-document");
    const margin = 45;
    const maxWidth = 1920;
    const maxHeight = 1800;
    const rules = document.createElement("style");
    rules.textContent = `
        @page { size: ${pageWidth}px ${pageHeight}px; margin: ${margin}px; }
        html, body { margin: 0 !important; padding: 0 !important; width: auto !important; }
        #bc-document {
            display: block !important;
            position: static !important;
            overflow: visible !important;
            margin: 0 !important;
            padding: 0 !important;
            font: 15px/1.5 system-ui, sans-serif;
            color: #18202b;
            overflow-wrap: anywhere;
            -webkit-print-color-adjust: exact;
        }
        #bc-document :is(h1,h2,h3,h4,h5,h6) { break-after: avoid; }
        #bc-document pre { white-space: pre-wrap !important; overflow-wrap: anywhere !important; }
        #bc-document table { border-collapse: collapse; }
        #bc-document :is(td,th) { padding: 5px 8px; border: 1px solid #b9c2cc; }
        #bc-document th { background: #eef1f4; }
        #bc-document figure { margin: 0.8em 0; }
        #bc-document thead { display: table-header-group !important; }
        #bc-document tfoot { display: table-footer-group !important; }
        #bc-document :is(tr,figure,img,svg) {
            break-inside: avoid !important;
            page-break-inside: avoid !important;
        }
        #bc-document table { break-inside: auto !important; }
    `;
    document.head.append(rules);

    const diagrams = [...root.querySelectorAll("pre > code.language-mermaid")];
    if (diagrams.length > 50) throw new Error("A document can contain up to 50 Mermaid diagrams.");
    if (diagrams.length > 0) {
        if (!globalThis.mermaid) throw new Error("The bundled Mermaid renderer is missing.");
        globalThis.mermaid.initialize({
            startOnLoad: false,
            securityLevel: "strict",
            suppressErrorRendering: true,
            htmlLabels: false,
            flowchart: { htmlLabels: false, useMaxWidth: false },
            maxTextSize: 20000,
            maxEdges: 250,
        });
        for (const [index, diagram] of diagrams.entries()) {
            const source = diagram.textContent.trim();
            if (source.startsWith("---") || /%%\s*\{/.test(source)) {
                throw new Error(`Mermaid diagram ${index + 1} uses embedded configuration. Remove the configuration and export again.`);
            }
            try {
                const result = await globalThis.mermaid.render(`bc-mermaid-${index}`, source);
                const figure = document.createElement("figure");
                figure.innerHTML = result.svg;
                diagram.parentElement.replaceWith(figure);
            } catch {
                throw new Error(`Mermaid diagram ${index + 1} could not be rendered. Check its syntax and size.`);
            }
        }
    }

    const set = (node, name, value) => node.style.setProperty(name, value, "important");
    const px = value => `${value}px`;
    await document.fonts.ready;
    await Promise.all([...root.querySelectorAll("img")].map(img => {
        img.loading = "eager";
        return img.decode().catch(() => {});
    }));

    const graphicSizes = new WeakMap();
    const pageNames = new Map();
    function assignPage(group, width, height) {
        if (width === pageWidth && height === pageHeight) return;
        const size = `${width}px ${height}px`;
        if (!pageNames.has(size)) {
            const name = `bc_sheet_${pageNames.size}`;
            pageNames.set(size, name);
            rules.sheet.insertRule(`@page ${name} { size: ${size}; margin: ${margin}px; }`, rules.sheet.cssRules.length);
        }
        set(group, "page", pageNames.get(size));
    }

    const portraitWidth = pageWidth - 2 * margin;
    set(root, "width", px(portraitWidth));
    for (const group of root.children) {
        const tables = [...(group.matches("table") ? [group] : []), ...group.querySelectorAll("table")];
        const graphics = [...(group.matches("svg,img") ? [group] : []), ...group.querySelectorAll("svg,img")]
            .filter(node => !node.parentElement.closest("svg"));
        if (tables.length + graphics.length === 0) continue;

        // Screen layouts commonly clip wide content inside scroll containers.
        // In print those containers need to expand and their content needs to paginate.
        const containers = new Set();
        for (const block of [...tables, ...graphics]) {
            for (let parent = block.parentElement; parent !== root; parent = parent.parentElement) {
                containers.add(parent);
            }
        }
        for (const container of containers) {
            const style = getComputedStyle(container);
            if (style.overflowX !== "visible" || style.overflowY !== "visible") {
                set(container, "overflow", "visible");
                set(container, "height", "auto");
                set(container, "max-height", "none");
                set(container, "width", "auto");
                set(container, "max-width", "100%");
            }
        }

        let requiredWidth = portraitWidth;
        for (const table of tables) {
            set(table, "width", "max-content");
            set(table, "min-width", "0");
            set(table, "max-width", "none");
            set(table, "table-layout", "auto");
            requiredWidth = Math.max(requiredWidth, Math.ceil(table.getBoundingClientRect().width) + 2);
        }
        for (const node of graphics) {
            const bounds = node.getBoundingClientRect();
            const view = node.viewBox?.baseVal;
            const authoredWidth = Number.parseFloat(node.getAttribute("width"));
            const width = node.getAttribute("width")?.endsWith("%") ? undefined : authoredWidth;
            const intrinsic = width || (node.matches("img") ? node.naturalWidth : view?.width) || bounds.width;
            const height = view?.height || node.naturalHeight || bounds.height;
            const ratioWidth = view?.width || node.naturalWidth || bounds.width;
            const ratio = height > 0 && ratioWidth > 0 ? ratioWidth / height : 1;
            if (view && !view.width && bounds.width > 0 && bounds.height > 0) {
                node.setAttribute("viewBox", `0 0 ${bounds.width} ${bounds.height}`);
            }
            requiredWidth = Math.max(requiredWidth, Math.ceil(intrinsic) + 2);
            graphicSizes.set(node, { intrinsic, ratio });
        }

        const wide = requiredWidth > portraitWidth + 1;
        const width = wide ? Math.min(maxWidth, Math.max(pageHeight, requiredWidth + 2 * margin)) : pageWidth;
        let height = wide ? pageWidth : pageHeight;
        const contentWidth = width - 2 * margin - 3;
        set(root, "width", px(width - 2 * margin));
        set(group, "max-width", "100%");
        set(group, "min-width", "0");
        for (const table of tables) {
            set(table, "width", "100%");
            set(table, "max-width", "100%");
            for (const cell of table.querySelectorAll("td,th")) {
                set(cell, "white-space", "normal");
                set(cell, "overflow-wrap", "anywhere");
                set(cell, "min-width", "0");
            }
        }
        for (const node of graphics) {
            const { intrinsic, ratio } = graphicSizes.get(node);
            if (intrinsic <= 0) continue;
            const chartWidth = Math.min(contentWidth, intrinsic, ratio * (maxHeight - 2 * margin - 100));
            set(node, "display", "block");
            set(node, "width", px(chartWidth));
            set(node, "height", px(chartWidth / ratio));
            set(node, "min-width", "0");
            set(node, "min-height", "0");
            set(node, "max-width", "100%");
            set(node, "max-height", "none");
            set(node, "object-fit", "contain");
        }
        for (const table of tables) {
            if (table.getBoundingClientRect().width > width - 2 * margin + 1) {
                set(table, "table-layout", "fixed");
            }
        }
        for (const table of tables) {
            const tableBounds = table.getBoundingClientRect();
            if (tableBounds.width > width - 2 * margin + 1 || table.scrollWidth > tableBounds.width + 2) {
                throw new Error("A table is wider than the largest export page. Reduce its columns or remove fixed widths.");
            }
            const header = table.tHead?.getBoundingClientRect().height ?? 0;
            const footer = table.tFoot?.getBoundingClientRect().height ?? 0;
            for (const row of table.rows) {
                if (row.parentElement === table.tHead || row.parentElement === table.tFoot) continue;
                height = Math.max(height, Math.ceil(row.getBoundingClientRect().height + header + footer + 2 * margin + 12));
            }
        }
        const protectedBlocks = new Set(graphics.map(node => node.closest("figure") ?? node));
        for (const block of protectedBlocks) {
            set(block, "max-width", "100%");
            const bounds = block.getBoundingClientRect();
            if (bounds.width > width - 2 * margin + 1 || block.scrollWidth > bounds.width + 2) {
                throw new Error("A chart is wider than the export page. Remove fixed widths around its figure.");
            }
            height = Math.max(height, Math.ceil(bounds.height + 2 * margin + 22));
        }
        if (height > maxHeight) throw new Error("A table row or chart is taller than the largest export page.");
        assignPage(group, width, height);
        set(root, "width", px(portraitWidth));
    }
    root.style.removeProperty("width");
    return "ready";
})
