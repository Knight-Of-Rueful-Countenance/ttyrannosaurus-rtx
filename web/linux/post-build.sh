#!/bin/sh
# Runs on the PC that builds the image. $1 is what will become its / folder.
set -e
T=$1
find "$T/root" "$T/etc/inittab" "$T/etc/motd" "$T/etc/profile" -type f -exec chmod 644 {} +
chmod +x "$T/etc/start" "$T/etc/fit" "$T/etc/terminal"
chmod 755 "$T"/usr/bin/sudo "$T"/usr/bin/curl "$T"/usr/bin/ping "$T"/usr/bin/upload "$T"/usr/bin/download "$T"/usr/bin/factory-reset "$T"/usr/bin/trtx "$T"/usr/bin/wget "$T"/usr/bin/apt "$T"/usr/lib/apt/bin/*

ln -sf apt "$T/usr/bin/apt-get"

# Some programs wait in the wings until apt "installs" them. Until then, a note says how, like on Ubuntu.
for p in cowsay lua tmux tree; do
	if [ -e "$T/usr/bin/$p" ] && ! grep -q "can be installed with" "$T/usr/bin/$p"; then
		mv -f "$T/usr/bin/$p" "$T/usr/lib/apt/bin/$p"
	fi
	[ -x "$T/usr/lib/apt/bin/$p" ] || { echo "$p is missing" >&2; exit 1; }
	printf '#!/bin/sh\necho "Command %s not found, but can be installed with: apt install %s" >&2\nexit 127\n' $p $p > "$T/usr/bin/$p"
	chmod 755 "$T/usr/bin/$p"
done
rm -f "$T/usr/bin/luac"

# No network, no Perl and no Python in there, so these are only weight.
rm -rf "$T/etc/init.d" "$T/etc/network" "$T/usr/share/gitweb" "$T/usr/share/perl5" "$T/usr/share/bash-completion"
rm -f "$T"/usr/bin/git-cvsserver "$T"/usr/bin/git-shell "$T"/usr/bin/scalar
(cd "$T/usr/libexec/git-core" && rm -f git-daemon git-http-backend git-imap-send git-instaweb git-p4 git-svn git-send-email \
	git-cvs* git-archimport git-gui* git-citool scalar git-sh-prompt)

# Two copies of one repo, which disagree about an asteroid.
export HOME=/nonexistent GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
rm -rf "$T/root/extinction" "$T/srv"
mkdir -p "$T/srv" "$T/root/extinction"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
save() { # who, when, what
	export GIT_AUTHOR_NAME="$1" GIT_AUTHOR_EMAIL="$1@cretaceous.invalid" GIT_AUTHOR_DATE="$2 +0000"
	export GIT_COMMITTER_NAME="$1" GIT_COMMITTER_EMAIL="$GIT_AUTHOR_EMAIL" GIT_COMMITTER_DATE="$GIT_AUTHOR_DATE"
	git add -A && git commit -q -m "$3"
}
cd "$T/root/extinction"
git init -q -b main .
printf 'Tyrannosaurus\nTriceratops\nStegosaurus (late)\nDiplodocus\n' > dinosaurs.txt
save rex '2024-01-01 09:00:00' 'Add dinosaurs'
printf 'Ferns\nMore ferns\n' > lunch.txt
save rex '2024-01-02 12:30:00' 'Add lunch'
git clone -q --bare . "$T/srv/extinction.git"

git clone -q "$T/srv/extinction.git" "$WORK/space"
cd "$WORK/space"
echo 'None' > dinosaurs.txt
echo 'A rock, 10 km across. No refunds.' > asteroid.txt
save space '2024-01-03 18:39:00' 'Add asteroid, remove dinosaurs'
git push -q origin main

cd "$T/root/extinction"
echo 'Chicken' >> dinosaurs.txt
save rex '2024-01-03 09:15:00' 'Add chicken, just in case'
git remote add origin /srv/extinction.git
# What Rex last heard, which was before the asteroid.
git update-ref refs/remotes/origin/main HEAD~1
git config branch.main.remote origin
git config branch.main.merge refs/heads/main
rm -f .git/hooks/*.sample "$T"/srv/extinction.git/hooks/*.sample
git -C "$T/srv/extinction.git" remote remove origin
