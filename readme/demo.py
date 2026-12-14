"""Build the original dusk circuit source or compose the GPU results."""
from pathlib import Path
import math, random, sys
from PIL import Image, ImageDraw, ImageFont

root = Path("target/demo")
root.mkdir(parents=True, exist_ok=True)
size = (448, 256)
rng = random.Random(23)
sky = Image.new("RGB", size)
d = ImageDraw.Draw(sky)
for y in range(256):
    t = min(1, y / 165)
    d.line((0,y,448,y), tuple(round(a+(b-a)*t**2) for a,b in zip((22,28,65),(249,132,115))))
for _ in range(85):
    d.point((rng.randrange(448),rng.randrange(94)), "#bac8ea")
d.ellipse((288,57,368,137), "#ffdf90")
for step,color,base in [(60,"#945379",136),(38,"#523d6c",161),(20,"#202849",177)]:
    for x in range(-20,448,step):
        top=base-rng.randrange(15,63)
        d.rectangle((x,top,x+step-2,188),color)
        if step==20:
            for j in range(top+5,172,8):
                if rng.random()<0.45:
                    d.line((x+4,j,x+12,j),"#e99383")
d.rectangle((0,170,448,256),"#101c30")
for y in [175,181,225,243]: d.line((0,y,448,y),"#345470",2)
for x in range(0,448,32): d.line((x,182,x-65,256),"#284460")
for x in range(0,448,22): d.line((x,172,x+13,172),"#5ad7cd",2)

def source(i):
    im=sky.copy()
    x=round(225-154*math.cos(math.tau*i/48))
    y=197-round(9*math.sin(math.tau*i/24))
    car=Image.new("RGBA",(126,74))
    p=ImageDraw.Draw(car)
    p.ellipse((9,52,116,65),"#020b19")
    p.polygon([(4,18),(31,19),(34,26),(52,9),(78,9),(96,26),(119,31),(124,46),(115,52),(6,52)],"#4ce3c4")
    p.polygon([(40,26),(55,12),(75,12),(89,26)],"#10263d")
    p.line((68,12,69,26),"#4ce3c4",3)
    p.line((13,31,110,31),"#d2fff0",2)
    p.rectangle((5,32,14,38),"#ff6062")
    p.rectangle((107,33,119,37),"#fff7be")
    p.polygon([(49,36),(70,36),(64,46),(43,46)],"#154359")
    for u in (28,97):
        for r,c in [(15,"#081425"),(10,"#99f5de"),(7,"#263651"),(3,"#c9ffee")]:
            p.ellipse((u-r,49-r,u+r,49+r),c)
    im.paste(car,(x-63,y-49),car)
    return im.convert("RGBA")

if sys.argv[1]=="source":
    for i in range(49): (root/f"src{i}.rgba").write_bytes(source(i).tobytes())
else:
    def font(n):
        return ImageFont.truetype(sys.argv[2],n)
    def load(name):
        return Image.frombytes("RGBA",size,(root/name).read_bytes()).convert("RGB")
    frames=[]
    for j in range(192):
        i,phase=divmod(j,4)
        src=load(f"src{i}.rgba")
        out=load(f"mid{i+1}-{phase}.rgba") if phase else src
        im=Image.new("RGB",(928,346),"#0d1727")
        pen=ImageDraw.Draw(im)
        for x,label,pic,color in [(12,"OFF    /    12 FPS",src,"#d5ddea"),(468,"4x    /    48 FPS",out,"#59ead2")]:
            im.paste(pic,(x,46))
            pen.text((x+4,12),label,font=font(19),fill=color)
        pen.text((16,314),"FluxScale    /    Real time",font=font(16),fill="#a8bed2")
        pen.text((472,314),"FlyHigh    /    4x frame generation",font=font(16),fill="#59ead2")
        frames.append(im)
    palette=frames[0].quantize(192)
    frames=[f.quantize(palette=palette,dither=Image.Dither.NONE) for f in frames]
    frames[0].save("readme/comparison.gif",save_all=True,append_images=frames[1:],loop=0,duration=([20]*6+[30]+[20]*5)*16,optimize=False)
