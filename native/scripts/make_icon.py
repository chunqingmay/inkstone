"""将已确认的构成主义原图转换为 Windows 图标资源，不重绘原设计。"""
from pathlib import Path
from PIL import Image


def create_icon():
    """保留完整方形构图，生成窗口 PNG 及七种尺寸的 ICO。"""
    assets = Path(__file__).resolve().parent.parent / 'assets'
    image = Image.open(assets / 'constructivist-original.png').convert('RGBA')
    image = image.resize((512, 512), Image.Resampling.LANCZOS)
    image.save(assets / 'icon.png')
    image.save(assets / 'icon.ico', sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])


if __name__ == '__main__':
    create_icon()
