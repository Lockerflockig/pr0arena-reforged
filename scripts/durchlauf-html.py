#!/usr/bin/env python3
"""Erzeugt DURCHLAUF.html aus DURCHLAUF.md – Diagramme groß, mit Zoom und Vollbild.

Aufruf (im Repo-Root):  python scripts/durchlauf-html.py
Die HTML-Datei lädt marked + mermaid vom CDN und funktioniert per Doppelklick (file://).
"""
import html
import pathlib

root = pathlib.Path(__file__).resolve().parent.parent
md = (root / "DURCHLAUF.md").read_text(encoding="utf-8")

page = """<!doctype html>
<html lang="de">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>pr0arena – Durchlauf</title>
<style>
  :root { --bg:#0b0d16; --panel:#12141f; --text:#e9edf5; --muted:#8b93a7; --line:#262a3b; --accent:#5ee7ff; }
  * { box-sizing: border-box; }
  body { margin:0; background:var(--bg); color:var(--text); font:15px/1.55 system-ui, -apple-system, "Segoe UI", sans-serif; }
  main { max-width: 1500px; margin: 0 auto; padding: 24px 28px 80px; }
  h1, h2 { font-weight:600; } h2 { margin-top: 48px; border-bottom:1px solid var(--line); padding-bottom:6px; }
  a { color: var(--accent); }
  code { background:#1b1e2c; padding:1px 5px; border-radius:4px; font-size:.9em; }
  table { border-collapse: collapse; width:100%; margin: 14px 0; font-size:.92rem; }
  th, td { border:1px solid var(--line); padding:6px 9px; text-align:left; vertical-align:top; }
  th { background:#161928; }
  hr { border:0; border-top:1px solid var(--line); margin:36px 0; }
  .diagram { position:relative; background:#fff; border-radius:10px; padding:18px; margin:16px 0; overflow:auto; }
  .diagram svg { display:block; margin:0 auto; height:auto; }
  .tools { position:sticky; top:0; z-index:5; display:flex; gap:8px; align-items:center; padding:8px 0; background:var(--bg); }
  .tools button { font:inherit; background:#1b1e2c; color:var(--text); border:1px solid var(--line); padding:5px 12px; cursor:pointer; }
  .tools button:hover { border-color:var(--accent); }
  .hint { color:var(--muted); font-size:.85rem; }
  .full { position:fixed; inset:0; z-index:50; background:#fff; overflow:auto; padding:24px; cursor:zoom-out; }
  .full svg { width:100% !important; max-width:none !important; height:auto; }
</style>
</head>
<body>
<main>
  <div class="tools">
    <span class="hint">Diagrammgröße:</span>
    <button data-zoom="-0.25">−</button>
    <button data-zoom="0">100&nbsp;%</button>
    <button data-zoom="0.25">+</button>
    <span class="hint" id="zoomlabel"></span>
    <span class="hint">· Klick auf ein Diagramm = Vollbild (nochmal klicken oder Esc schließt)</span>
  </div>
  <div id="content"></div>
</main>
<script type="text/markdown" id="md">__MD__</script>
<script src="https://cdn.jsdelivr.net/npm/marked@14/marked.min.js"></script>
<script src="https://cdn.jsdelivr.net/npm/mermaid@11/dist/mermaid.min.js"></script>
<script>
(async () => {
  const md = document.getElementById('md').textContent;
  const content = document.getElementById('content');
  content.innerHTML = marked.parse(md);

  // ```mermaid-Blöcke durch Diagramm-Container ersetzen
  mermaid.initialize({ startOnLoad: false, theme: 'default', fontSize: 18,
    flowchart: { useMaxWidth: false }, sequence: { useMaxWidth: false, actorFontSize: 16, messageFontSize: 16, noteFontSize: 15 } });
  const blocks = [...content.querySelectorAll('pre > code.language-mermaid')];
  for (const [i, code] of blocks.entries()) {
    const box = document.createElement('div');
    box.className = 'diagram';
    try {
      const { svg } = await mermaid.render('d' + i, code.textContent);
      box.innerHTML = svg;
    } catch (e) {
      box.textContent = 'Diagramm-Fehler: ' + e;
    }
    code.parentElement.replaceWith(box);
  }

  // Zoom: Grundgröße = natürliche Breite des SVG
  let zoom = 1.25;
  const label = document.getElementById('zoomlabel');
  function applyZoom() {
    document.querySelectorAll('.diagram svg').forEach((svg) => {
      const w = parseFloat(svg.getAttribute('width')) || svg.viewBox.baseVal.width;
      if (!svg.dataset.base) svg.dataset.base = w;
      svg.style.width = (svg.dataset.base * zoom) + 'px';
      svg.style.maxWidth = 'none';
    });
    label.textContent = Math.round(zoom * 100) + ' %';
  }
  document.querySelectorAll('[data-zoom]').forEach((b) => b.addEventListener('click', () => {
    const d = parseFloat(b.dataset.zoom);
    zoom = d === 0 ? 1 : Math.max(0.5, Math.min(3, zoom + d));
    applyZoom();
  }));
  applyZoom();

  // Vollbild per Klick
  document.addEventListener('click', (e) => {
    const full = document.querySelector('.full');
    if (full) { full.remove(); return; }
    const box = e.target.closest('.diagram');
    if (!box) return;
    const overlay = document.createElement('div');
    overlay.className = 'full';
    overlay.innerHTML = box.innerHTML;
    document.body.appendChild(overlay);
  });
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape') document.querySelector('.full')?.remove(); });
})();
</script>
</body>
</html>
"""

# </script> im Markdown würde den Script-Block beenden – entschärfen
safe_md = md.replace("</script", "<\\/script")
(root / "DURCHLAUF.html").write_text(page.replace("__MD__", safe_md), encoding="utf-8")
print("DURCHLAUF.html geschrieben")
