"""Transparent 2560x1440 cards in the game's fallback font."""
import pathlib
from PIL import Image,ImageDraw,ImageFont,ImageFilter
H=pathlib.Path(__file__).resolve().parent
F=str(H.parents[1]/"assets"/"fonts"/"DejaVuSansMono-Bold.ttf")
def card(name,text,y=1010,size=120,col=(255,255,255),mid=1280):
    im=Image.new("RGBA",(2560,1440)); f=ImageFont.truetype(F,size); d=ImageDraw.Draw(im)
    w=d.textlength(text,font=f); x=mid-w/2
    glow=Image.new("RGBA",im.size); g=ImageDraw.Draw(glow)
    g.rectangle((x-60,y-size*.75,x+w+60,y+size*.75),fill=(10,2,24,215)); 
    im=Image.alpha_composite(im,glow); d=ImageDraw.Draw(im)
    d.rectangle((x-60,y+size*.75,x+w+60,y+size*.75+10),fill=(255,60,150,255))
    d.text((mid,y),text,font=f,fill=col+(255,),anchor="mm"); (H/"cards").mkdir(exist_ok=True); im.save(H/"cards"/(name+".png"))
Y=(255,214,64)
card("terminal","THIS IS A TERMINAL."); card("cursor","THE CURSOR IS A DINOSAUR.",col=(90,255,130))
card("orbit","LETTERS FALL FROM ORBIT"); card("hole","cls OPENS A BLACK HOLE"); card("fire","ERRORS CATCH FIRE",col=(255,140,60))
card("pull","THERE ARE LOOT EGGS",y=1130); card("sans","THE JACKPOT IS COMIC SANS",y=1130,col=Y)
card("pass","AND A BATTLE PASS",y=1240,size=100); card("ad","AND ADVERTS",y=1240,size=100); card("cookie","AND A COOKIE",y=300); card("guilt","AND IT MISSES YOU",y=1130)
for i,t in enumerate(["NOBODY","ASKED","FOR","THIS"]): card(f"n{i}",t,y=1010 if i<3 else 1250,size=190,col=Y)
card("end","FREE. WINDOWS AND LINUX.",y=1310,size=80,mid=690)
