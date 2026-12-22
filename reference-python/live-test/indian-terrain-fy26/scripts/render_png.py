"""PDF page(s) -> PNG with pymupdf. Usage: render_png.py <pdf> <png> [page=0] [zoom=2]"""
import sys

import fitz

pdf, png = sys.argv[1], sys.argv[2]
page = int(sys.argv[3]) if len(sys.argv) > 3 else 0
zoom = float(sys.argv[4]) if len(sys.argv) > 4 else 2
doc = fitz.open(pdf)
doc[page].get_pixmap(matrix=fitz.Matrix(zoom, zoom)).save(png)
print(png, f"pages={len(doc)}")
