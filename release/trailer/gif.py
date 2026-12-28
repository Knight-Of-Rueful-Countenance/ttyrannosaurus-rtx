"""demo.gif for the README: typing, a black hole and six meteors."""
import pathlib,subprocess,imageio_ffmpeg
H=pathlib.Path(__file__).resolve().parent; ff=imageio_ffmpeg.get_ffmpeg_exe()
P=[("orbit",.6,2.4),("hole",.1,3.0),("force",0,3.6)]
a=[ff,"-y","-loglevel","error"]
for t,s,d in P: a+=["-ss",str(s),"-t",str(d),"-i",str(H/"takes"/t/"v.mkv")]
f="".join(f"[{i}:v]fps=12,scale=600:-2:flags=lanczos,setsar=1[a{i}];" for i in range(3))+"[a0][a1][a2]concat=n=3:v=1,split[x][y];[x]palettegen=max_colors=96:stats_mode=diff[p];[y][p]paletteuse=dither=bayer:bayer_scale=5:diff_mode=rectangle"
subprocess.run(a+["-filter_complex",f,"-loop","0",str(H/"demo.gif")],check=True); print((H/"demo.gif").stat().st_size/1e6,"MB")
