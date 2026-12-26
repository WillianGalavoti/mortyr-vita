"""Icone e fundo da LiveArea, desenhados aqui: nada do jogo original entra no pacote.
Uso: python vita-imagens.py (precisa do Pillow 10.1 ou mais novo).
O Vita so aceita PNG de 8 bits com paleta."""
import os
from PIL import Image, ImageDraw, ImageFont

here = os.path.join(os.path.dirname(os.path.abspath(__file__)), "vita", "sce_sys")
DARK, LINE, TEXT, SOFT = (18, 20, 26), (52, 60, 76), (232, 234, 240), (140, 150, 170)


def art(w, h, name, lines):
    """`lines` = (texto, altura do centro 0..1, tamanho, cor)."""
    im = Image.new("RGB", (w, h), DARK)
    d = ImageDraw.Draw(im)
    m = max(4, h // 32)
    d.rectangle([m, m, w - 1 - m, h - 1 - m], outline=LINE, width=max(1, h // 128))
    for text, y, size, color in lines:
        d.text((w / 2, h * y), text, font=ImageFont.load_default(size), fill=color, anchor="mm")
    im.quantize(64, dither=Image.Dither.NONE).save(os.path.join(here, name))


art(128, 128, "icon0.png", [("MORTYR", 0.42, 24, TEXT), ("port", 0.64, 20, SOFT)])
art(840, 500, "livearea/contents/bg0.png", [("MORTYR port", 0.24, 76, TEXT), ("unofficial fan project", 0.37, 26, SOFT)])
art(280, 158, "livearea/contents/startup.png", [("MORTYR port", 0.5, 36, TEXT)])
