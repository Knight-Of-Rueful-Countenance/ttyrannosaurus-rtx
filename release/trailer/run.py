"""Films the takes, and makes the logo and the music. python run.py <quality> <WxH> [take...]"""
import os,sys,subprocess,shutil,time,datetime,pathlib
import imageio_ffmpeg
H=pathlib.Path(__file__).resolve().parent; EXE=str(H.parents[1]/"target"/"release"/"trtx.exe")
os.environ["TRTX_FFMPEG"]=imageio_ffmpeg.get_ffmpeg_exe()
SHOT="wait 3\ntype cat facts.txt\nkey enter\nwait 1.5\ndismiss\n"
T={
"force":SHOT+"wait 1\ntype git push --forc\nfilm F\ntype e\nwait 0.1\nkey enter\nwait 5\n",
"calm":"wait 5\ndismiss\nwait 1\nfilm F\nwait 3.8\n",
"orbit":SHOT+"wait 1\nfilm F\ntype echo every single letter falls from orbit and lands with a thud\nwait 1.2\n",
"hole":SHOT+"wait 1\ntype cl\nfilm F\nwait 0.3\ntype s\nwait 0.2\nkey enter\nwait 4.5\n",
"fire":SHOT+"wait 1\ntype make di\nfilm F\ntype nner\nwait 0.2\nkey enter\nwait 4.6\n",
"pull":SHOT+"wait 0.5\nfilm F\npull\nwait 5\n",
"pass":SHOT+"wait 1\nfilm F\nwait 0.1\npass\nwait 2.6\n",
"ad":SHOT+"wait 1\nfilm F\nwait 0.1\nad\nwait 2.6\n",
"cookie":SHOT+"wait 1\nfilm F\nwait 0.1\n"+"click 0.948 0.922\nwait 0.14\n"*16+"wait 0.5\n",
"guilt":SHOT+"neglect 65\nwait 1.6\nfilm F\nwait 3.6\n",
"league":SHOT+"league 3\nweekxp 900\nwait 1\nact LEADERBOARD\nfilm F\nwait 1.5\n",
"water":SHOT+"wear SKY: UNDERWATER\nequip HOLOGRAM LETTERS\nequip DISCO REX\nwait 1\nfilm F\ntype echo glub glub glub\nwait 0.4\n",
"sun":SHOT+"wear SKY: THE ACTUAL SUN\nequip T. REXTRA LARGE\nwait 1\nfilm F\ntype echo is it hot in here\nwait 0.2\n",
"server":SHOT+"wear SKY: SERVER ROOM\nequip SOLID GOLD REX\nmaterial 1\nwait 1\nfilm F\ntype echo make me rich\nwait 0.4\n",
"meat":SHOT+"material 3\nequip PINK REX\nwait 1\nfilm F\ntype echo why is it meat\nwait 0.4\n",
"poop":SHOT+"equip CHEESE LETTERS\nequip POOP METEOR\nwait 1\nmeteor\nfilm F\nwait 2.5\n",
"zero":SHOT+"wait 43\nfilm F\nwait 4\n",
"rm":"wait 5\ndismiss\nwait 1\nfilm F\nwait 0.4\ntype rm trailer.mp4\nwait 0.5\nkey enter\nwait 3\n",
"menu":SHOT+"wait 1\nact MENU\nfilm F\nwait 1.5\n",
"roar":"wait 4\nfilm F\ntype sudo\nkey enter\nwait 1.5\n",
}
def take(n,q,size):
    d=H/"takes"/n; shutil.rmtree(d,ignore_errors=True); d.mkdir(parents=True); (d/"dino").mkdir(); shutil.copy(H/"facts.txt",d/"dino")
    (d/"dino"/"trailer.mp4").write_text("x")
    (d/"s.txt").write_text(f"quality {q}\n"+T[n].replace("film F","film "+str(d/"v.mkv")).replace("shot c.png","shot "+str(d/"c.png")))
    day=(datetime.date.today()-datetime.date(1970,1,1)).days
    (d/"save.txt").write_text(f"amber=48210\nxp=61000\nstreak=12\nbest_streak=12\nlast_day={day}\npity=89\npulls=40\ntutorial=4\nhints=4294967295\nlevel.0=3\ncount.0=60\npacks=1\nleague=2\nweek_xp=700\nweek={(day+3)//7}\n")
    t=time.time()
    r=subprocess.run([EXE,"--script",str(d/"s.txt"),"--size",size,"--cell",str(int(size.split("x")[1])*64//1440),"--no-music","--save",str(d/"save.txt"),"--","powershell.exe","-NoLogo","-NoProfile","-ExecutionPolicy","Bypass","-NoExit","-File",str(H/"prof.ps1"),str(d/"dino")],capture_output=True,text=True,encoding="utf-8",errors="replace")
    print(n,r.returncode,f"{time.time()-t:.0f}s",(r.stdout+r.stderr).strip().splitlines()[-1:],flush=True)
if __name__=="__main__":
    q,size,*names=sys.argv[1:]
    if not names:
        (H/"logo.txt").write_text(f"wait 0.5\nart cover {H/'logo.png'}\n")
        subprocess.run([EXE,"--script",str(H/"logo.txt"),"--size","2560x1440","--quality","3","--mute"],check=True)
        subprocess.run([EXE,"--export-music",str(H/"music.wav")],check=True)
    for n in names or T: take(n,q,size)
