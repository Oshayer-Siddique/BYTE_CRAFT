(async (pageWidth, pageHeight, portraitMarkdown) => {
    const root = document.getElementById("bc-document");
    const margin = 45;
    const maxWidth = 1920;
    const maxHeight = 1800;
    const portraitWidth = pageWidth - 2 * margin;
    const portraitHeight = pageHeight - 2 * margin;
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

    const mermaidSources = new WeakMap();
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
                const figure = document.createElement("figure");
                const result = await globalThis.mermaid.render(`bc-mermaid-${index}`, source);
                figure.innerHTML = result.svg;
                const svg = figure.querySelector("svg");
                const direction = /^(\s*(?:flowchart|graph)\s+)(?:LR|RL)\b/m;
                if (portraitMarkdown && (svg?.viewBox.baseVal.width ?? 0) > portraitWidth && direction.test(source)) {
                    const vertical = source.replace(direction, "$1TB");
                    try {
                        const reflowed = await globalThis.mermaid.render(`bc-mermaid-portrait-${index}`, vertical);
                        figure.innerHTML = reflowed.svg;
                    } catch {
                        // Preserve the original diagram if Mermaid cannot lay it out vertically.
                    }
                }
                mermaidSources.set(figure, source);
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

    if (portraitMarkdown) {
        // Embedded Markdown CSS can style content, but it cannot override the selected paper.
        function removePageRules(sheet) {
            for (let index = sheet.cssRules.length - 1; index >= 0; index--) {
                const rule = sheet.cssRules[index];
                if (rule.type === CSSRule.PAGE_RULE) sheet.deleteRule(index);
                else if (rule.cssRules) removePageRules(rule);
            }
        }
        for (const style of root.querySelectorAll("style")) {
            if (style.sheet) removePageRules(style.sheet);
        }
        for (const styled of root.querySelectorAll("[style]")) {
            if (styled.style.getPropertyValue("page")) set(styled, "page", "auto");
        }
        rules.textContent += `
            #bc-document :is(p,li,blockquote,td,th) { overflow-wrap: anywhere !important; }
            #bc-document .bc-stacked-caption { font-weight: 650; margin: 0.7em 0 0.3em; break-after: avoid; }
            #bc-document .bc-stacked-table { margin: 0.7em 0; }
            #bc-document .bc-stacked-record { display: flow-root; break-inside: avoid-page; }
            #bc-document table.bc-stacked-continuation { table-layout: fixed; width: 100%; margin: 0.75em 0; }
            #bc-document .bc-stacked-continuation thead { break-inside: avoid !important; }
            #bc-document .bc-stacked-continuation :is(tr,td) { break-inside: auto !important; }
            #bc-document .bc-stacked-continuation :is(td,th) { padding: 0; border: 0; text-align: start; }
            #bc-document .bc-stacked-heading {
                margin: 0.75em 0 0.25em; padding: 4px 8px; border-top: 1px solid #b9c2cc;
                background: #eef1f4; font-weight: 650; break-after: avoid;
            }
            #bc-document .bc-stacked-field { padding: 2px 8px; overflow-wrap: anywhere; }
            #bc-document .bc-stacked-field > strong { margin-inline-end: 0.4em; }
            #bc-document * { page: auto !important; }
            #bc-document .bc-diagram-source { margin: 0.5em 0 1em; }
            #bc-document .bc-diagram-source > p { margin-bottom: 0.25em; break-after: avoid; }
        `;
        set(root, "width", px(portraitWidth));

        const boundedParents = new Set();
        for (const item of root.querySelectorAll("table,img,svg")) {
            for (let parent = item.parentElement; parent !== root; parent = parent.parentElement) {
                if (!parent.matches("svg") && !parent.closest("svg")) boundedParents.add(parent);
            }
        }
        for (const parent of boundedParents) {
            set(parent, "max-width", "100%");
            set(parent, "min-width", "0");
            if (getComputedStyle(parent).overflow !== "visible") {
                set(parent, "overflow", "visible");
                set(parent, "height", "auto");
                set(parent, "max-height", "none");
            }
        }

        // Use the source headings as field labels when a record needs more
        // columns than the page can carry comfortably.
        function stackTable(table) {
            const block = document.createElement("div");
            block.className = "bc-stacked-table";
            if (table.caption) {
                const caption = document.createElement("div");
                caption.className = "bc-stacked-caption";
                caption.append(...table.caption.childNodes);
                block.append(caption);
            }
            const headerRows = [...(table.tHead?.rows ?? [])];
            const stackLabels = new Map();
            const occupied = new Map();
            let bodyRow = 0;
            for (const [rowIndex, row] of [...table.rows].entries()) {
                const header = headerRows.includes(row);
                const footer = row.parentElement === table.tFoot;
                const record = document.createElement("div");
                record.className = "bc-stacked-record";
                const title = document.createElement("div");
                title.className = "bc-stacked-heading";
                if (!header) {
                    title.textContent = footer ? "Table summary" : `Row ${++bodyRow}`;
                    record.append(title);
                    block.append(record);
                }
                let column = 0;
                for (const cell of [...row.cells]) {
                    while ((occupied.get(column) ?? 0) > rowIndex) column++;
                    const span = Math.min(cell.colSpan, 1000);
                    const label = cell.textContent.trim().replace(/\s+/g, " ");
                    if (header && label) {
                        for (let offset = 0; offset < span; offset++) {
                            const key = column + offset;
                            const previous = stackLabels.get(key);
                            stackLabels.set(key, previous ? `${previous} / ${label}` : label);
                        }
                    }
                    if (cell.rowSpan > 1 || cell.rowSpan === 0) {
                        const until = cell.rowSpan === 0 ? table.rows.length : rowIndex + cell.rowSpan;
                        for (let offset = 0; offset < span; offset++) occupied.set(column + offset, until);
                    }
                    if (!header) {
                        const field = document.createElement("div");
                        field.className = "bc-stacked-field";
                        const name = document.createElement("strong");
                        name.textContent = `${stackLabels.get(column) || `Column ${column + 1}`}:`;
                        field.append(name, ...cell.childNodes);
                        record.append(field);
                    }
                    column += span;
                }
            }
            table.replaceWith(block);
        }

        // Work from the innermost tables outward so nested markup stays intact.
        for (const table of [...root.querySelectorAll("table")].reverse()) {
            let columns = 0;
            for (const row of table.rows) {
                let columnCount = 0;
                for (const cell of row.cells) columnCount += cell.colSpan;
                columns = Math.max(columns, columnCount);
            }
            const containerWidth = Math.min(portraitWidth, table.parentElement.getBoundingClientRect().width || portraitWidth);
            const boxes = [table, ...table.querySelectorAll("col,colgroup,tr,td,th")];
            for (const box of boxes) {
                set(box, "min-width", "0");
                set(box, "width", "auto");
                set(box, "height", "auto");
            }
            set(table, "width", "100%");
            set(table, "max-width", "100%");
            set(table, "table-layout", "fixed");
            for (const cell of table.querySelectorAll("td,th")) {
                set(cell, "white-space", "normal");
                set(cell, "overflow-wrap", "anywhere");
            }
            const header = table.tHead?.getBoundingClientRect().height ?? 0;
            const footer = table.tFoot?.getBoundingClientRect().height ?? 0;
            const tall = [...table.rows].some(row =>
                row.getBoundingClientRect().height + header + footer > portraitHeight - 20);
            const overflow = table.scrollWidth > table.getBoundingClientRect().width + 2;
            if (columns * 94 > containerWidth || tall || overflow) stackTable(table);
        }

        const graphics = [...root.querySelectorAll("svg,img")].filter(node => !node.parentElement.closest("svg"));
        for (const node of graphics) {
            const bounds = node.getBoundingClientRect();
            const view = node.viewBox?.baseVal;
            const width = view?.width || node.naturalWidth || bounds.width;
            const height = view?.height || node.naturalHeight || bounds.height;
            if (!(width > 0 && height > 0)) continue;
            if (view && !view.width) node.setAttribute("viewBox", `0 0 ${width} ${height}`);
            const figure = node.closest("figure");
            const caption = figure?.querySelector("figcaption")?.getBoundingClientRect().height ?? 0;
            const containerWidth = Math.min(portraitWidth, node.parentElement.getBoundingClientRect().width || portraitWidth);
            const scale = Math.min(1, (containerWidth - 2) / width, Math.max(40, portraitHeight - caption - 32) / height);
            set(node, "display", "block");
            set(node, "width", px(width * scale));
            set(node, "height", px(height * scale));
            set(node, "min-width", "0");
            set(node, "min-height", "0");
            set(node, "max-width", "100%");
            set(node, "max-height", "none");
            set(node, "object-fit", "contain");
            const source = figure && mermaidSources.get(figure);
            if (source && scale < 0.72) {
                const description = document.createElement("div");
                description.className = "bc-diagram-source";
                const title = document.createElement("p");
                title.textContent = "Diagram details";
                const code = document.createElement("pre");
                code.textContent = source;
                description.append(title, code);
                figure.after(description);
            }
        }
        // Give records taller than a sheet a repeating heading. Each field is its own
        // table row so the print engine can also fragment a single long field.
        for (const record of [...root.querySelectorAll(".bc-stacked-record")].reverse()) {
            if (record.getBoundingClientRect().height <= portraitHeight - 4) continue;
            const [heading, ...fields] = record.children;
            const table = document.createElement("table");
            table.className = "bc-stacked-continuation";
            const label = document.createElement("th");
            label.scope = "col";
            label.append(heading);
            table.createTHead().insertRow().append(label);
            const body = table.createTBody();
            for (const field of fields) body.insertRow().insertCell().append(field);
            record.replaceWith(table);
        }
        root.style.removeProperty("width");
        return "ready";
    }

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
