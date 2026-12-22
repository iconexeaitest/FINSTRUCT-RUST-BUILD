"""Rasterise selected PDF pages to PNG for visual inspection. usage: v5_render_png.py <pdf> <prefix> <pages comma list, 1-based>"""
import sys, pathlib
import pypdfium2 as pdfium
pdf, prefix, pages = sys.argv[1], sys.argv[2], [int(x) for x in sys.argv[3].split(",")]
doc = pdfium.PdfDocument(pdf)
out = pathlib.Path(__file__).resolve().parent / "png"
out.mkdir(exist_ok=True)
for p in pages:
    img = doc[p - 1].render(scale=1.4).to_pil()
    f = out / f"{prefix}_p{p:03d}.png"
    img.save(f)
    print(f)
