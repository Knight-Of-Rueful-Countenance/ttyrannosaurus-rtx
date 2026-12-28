"""Cuts the trailer. One bar of the music is 2.4 s, which is 144 frames."""
import pathlib,subprocess,sys,wave,concurrent.futures as cf
import numpy as np, imageio_ffmpeg
from PIL import Image
H=pathlib.Path(__file__).resolve().parent; ff=imageio_ffmpeg.get_ffmpeg_exe(); BAR=144
(H/"cut").mkdir(exist_ok=True)
RM=float(sys.argv[1]) if len(sys.argv)>1 else 2.85  # when the last take goes black
# take, start (s), frames, (centre x, centre y, zoom), cards (name, from, to), effects volume
S=[("force",0,216,None,[],1.0),
 ("calm",.5,96,None,[("terminal",.25,1.6)],1),
 ("calm",2.1,120,(.20,.14,2.6),[("cursor",.1,2.0)],1),
 ("orbit",0,2*BAR,None,[("orbit",.3,3.0)],1.0),
 ("hole",0,216,None,[("hole",.2,3.4)],1.1),
 ("fire",0,216,None,[("fire",.9,3.4)],1.0),
 ("pull",0,2*BAR,None,[("pull",.15,1.9),("sans",2.5,4.7)],1.0),
 ("pass",0,BAR,None,[("pass",.3,2.4)],1),
 ("ad",0,BAR,None,[("ad",.3,2.4)],1),
 ("cookie",0,BAR,(.84,.84,3.1),[("cookie",.2,2.4)],1.3),
 ("guilt",.6,BAR,None,[("guilt",.3,2.4)],1),
 ("water",.2,72,None,[("n0",0,2)],1),("sun",.2,72,None,[],1),
 ("server",.2,72,None,[("n1",0,2)],1),("meat",.2,72,(.33,.33,1.5),[],1),
 ("poop",.55,72,None,[("n2",0,2)],1),("zero",1.6,72,None,[],1),
 ("league",.2,72,None,[("n3",0,2)],1),("menu",.2,72,None,[],1),
 ("LOGO",0,2*BAR,None,[("end",.6,9)],1),
 ("rm",0,round(RM*60),(.33,.33,1.5),[],1.2),
 ("BLACK",0,45,None,[],1)]
ENC=["-c:v","libx264","-preset","fast","-crf","10","-pix_fmt","yuv420p","-r","60"]
def shot(i):
    t,at,n,z,cards,_=S[i]; out=H/"cut"/f"{i:02}.mp4"
    # Finished shots are kept until their line above changes. Delete cut/ after filming a take again.
    note=out.with_suffix(".txt"); spec=repr(S[i][:5])
    if out.exists() and note.exists() and note.read_text()==spec: return
    cut(i,out); note.write_text(spec)
def cut(i,out):
    t,at,n,z,cards,_=S[i]; base=[ff,"-y","-loglevel","error"]
    if t=="LOGO":
        src=Image.open(H/"logo.png").convert("RGB"); end=Image.open(H/"cards/end.png")
        p=subprocess.Popen(base+["-f","rawvideo","-pix_fmt","rgb24","-s","2560x1440","-r","60","-i","-"]+ENC+[str(out)],stdin=subprocess.PIPE)
        for f in range(n):
            k=1+.07*(1-f/n)**2; w,h=2560/k,1440/k; x,y=(2560-w)/2,(1440-h)/2
            im=src.transform((2560,1440),Image.AFFINE,(1/k,0,x,0,1/k,y),Image.BILINEAR)
            if f>=36: im.paste(end,(0,0),end)
            if f<10: im=Image.blend(im,Image.new("RGB",im.size,(255,240,220)),.9*(1-f/10))
            p.stdin.write(im.tobytes())
        p.stdin.close(); assert p.wait()==0; return
    if t=="BLACK":
        subprocess.run(base+["-f","lavfi","-i",f"color=black:s=2560x1440:r=60","-frames:v",str(n)]+ENC+[str(out)],check=True); return
    a=base+["-ss",f"{at}","-i",str(H/"takes"/t/"v.mkv")]
    for c in cards: a+=["-loop","1","-r","60","-i",str(H/"cards"/(c[0]+".png"))]
    fl="[0:v]setpts=PTS-STARTPTS"
    if z:
        cx,cy,k=z; w,h=int(2560/k)//2*2,int(1440/k)//2*2
        x=int(min(max(cx*2560-w/2,0),2560-w)); y=int(min(max(cy*1440-h/2,0),1440-h))
        fl+=f",crop={w}:{h}:{x}:{y},scale=2560:1440:flags=lanczos"
    fl+="[v0]"
    for j,(c,a0,a1) in enumerate(cards): fl+=f";[v{j}][{j+1}:v]overlay=enable='between(t,{a0},{a1})':shortest=0[v{j+1}]"
    r=subprocess.run(a+["-filter_complex",fl,"-map",f"[v{len(cards)}]","-frames:v",str(n)]+ENC+[str(out)],capture_output=True,text=True)
    assert r.returncode==0,(t,r.stderr)
def load(p,rate=48000):
    raw=subprocess.run([ff,"-loglevel","error","-i",str(p),"-f","f32le","-ac","2","-ar",str(rate),"-"],capture_output=True,check=True).stdout
    return np.frombuffer(raw,np.float32).reshape(-1,2)
def sound():
    total=sum(s[2] for s in S); mix=np.zeros((total*800,2),np.float32); start=[]; f=0
    for s in S: start.append(f); f+=s[2]
    at={}
    for s,b in zip(S,start): at.setdefault(s[0],b)
    def put(a,frame,gain=1.):
        i=round(frame*800); a=a[:len(mix)-i]; mix[i:i+len(a)]+=a*gain
    def fade(a,i,o):
        a=a.copy(); n=int(i*48000); m=int(o*48000)
        if n:a[:n]*=np.linspace(0,1,n)[:,None]
        if m:a[-m:]*=np.linspace(1,0,m)[:,None]
        return a
    for s,b in zip(S,start):
        if s[0] in("LOGO","BLACK"): continue
        a=load(H/"takes"/s[0]/"v.mkv.wav")[int(s[1]*48000):]
        a=a[:s[2]*800]; put(fade(a,.005,.05 if s[0]!="rm" else .01),b,s[5])
    roar=load(H/"takes/roar/v.mkv.wav")[int(.24*48000):int(1.5*48000)]; put(fade(roar,.01,.2),start[2]+6,1.6)
    m=load(H/"music.wav"); bar=int(2.4*48000)
    def tune(b0,b1,name,o=.03,g=.62): 
        assert at[name] is not None; put(fade(m[int(b0*bar):int(b1*bar)],.005,o),at[name],g)
    tune(16,17.5,"force",.05,.7); tune(0,15,"orbit",.02); tune(16,18,"LOGO",2.2,.75)
    # the last boom rings on under the black
    b=load(H/"takes/rm/v.mkv.wav")[int(RM*48000):]; put(fade(b[:45*800],0,.7),start[-1],1.2)
    mix=np.tanh(mix*1.1)
    with wave.open(str(H/"cut/mix.wav"),"wb") as w: w.setnchannels(2);w.setsampwidth(2);w.setframerate(48000);w.writeframes((mix*32000).astype("<i2").tobytes())
    print("bars:",{s[0]:b/BAR for s,b in zip(S,start)},"length",total/60)
if __name__=="__main__":
    with cf.ThreadPoolExecutor(3) as ex: list(ex.map(shot,range(len(S))))
    sound()
    (H/"cut/list.txt").write_text("".join(f"file '{i:02}.mp4'\n" for i in range(len(S))))
    r=subprocess.run([ff,"-hide_banner","-i",str(H/"cut/mix.wav"),"-af","loudnorm=I=-14:TP=-1.5:LRA=11:print_format=json","-f","null","-"],capture_output=True,text=True).stderr
    import json; j,_=json.JSONDecoder().raw_decode(r[r.rindex("{"):]); print("before",j["input_i"])
    ln=f"loudnorm=I=-14:TP=-1.5:LRA=11:measured_I={j['input_i']}:measured_TP={j['input_tp']}:measured_LRA={j['input_lra']}:measured_thresh={j['input_thresh']}:offset={j['target_offset']}:linear=true"
    subprocess.run([ff,"-y","-loglevel","error","-f","concat","-safe","0","-i",str(H/"cut/list.txt"),"-i",str(H/"cut/mix.wav"),"-af",ln,"-ar","48000","-c:v","libx264","-preset","fast","-crf","17","-pix_fmt","yuv420p","-c:a","aac","-b:a","256k","-movflags","+faststart",str(H/"trailer.mp4")],check=True)
