# The website's pictures, from made-up people. This one draws the desktop's into %TEMP%\ghosting-shots (needs python and
# ffmpeg) and leaves a profile there for phones.sh th|en, which takes the phone's on an emulator with a debug build.
# It adds its code to the tree, runs it, and puts the tree back.
D=$(cd "$(dirname "$0")" && pwd); S=$(cygpath "$TEMP")/ghosting-shots; mkdir -p "$S/art"; cd "$D/../.."
F="engine/src/chat.rs engine/src/chat/extra.rs desktop/src/chat.rs desktop/Cargo.toml Cargo.lock"
[ -z "$(git status --short $F)" ] || { echo "Commit first: $F"; exit 1; }
[ -f "$S/art/d.jpg" ] || { python "$D/draw.py" "$(cygpath -m "$S/art")"; . "$D/faces.sh"; for f in "$S"/art/*.png; do ffmpeg -nostdin -v error -y -i "$f" -q:v 3 "${f%.png}.jpg"; done; }
trap "git checkout -q $F" EXIT
cat "$D/engine_extra.rs" >> engine/src/chat.rs; cat "$D/extra_extra.rs" >> engine/src/chat/extra.rs
{ echo; echo '#[cfg(test)]'; cat "$D/render_show.rs"; } >> desktop/src/chat.rs
printf '\n[dev-dependencies]\negui_kittest = { version = "0.38", features = ["wgpu"] }\n' >> desktop/Cargo.toml
for l in th en; do
    R=$(mktemp -d -p "$S"); echo "$R" > "$S/last_$l"
    L=$l SHOTS=$(cygpath -m "$R") ART=$(cygpath -m "$S/art") cargo test -p ghosting render::shots || exit 1
    for n in 1 2 3; do ffmpeg -nostdin -v error -y -i "$R/$n.png" -c:v libwebp -quality 84 web/static/img/pc-$n-$l.webp; done
done
