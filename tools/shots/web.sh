# web.sh: the pictures of the website that aren't screenshots: QR codes for phones and the banner that shared links show.
set -e; cd "$(dirname "$0")/../.."; T=$(mktemp -d); I=web/static/img
rustc --edition 2021 -O --cap-lints allow --crate-type rlib --crate-name qrcode -o $T/libqrcode.rlib "$(ls ~/.cargo/registry/src/*/qrcode-0.14.1/src/lib.rs | head -1)"
rustc --edition 2021 -O --extern qrcode=$T/libqrcode.rlib -o $T/qr.exe tools/shots/qr.rs
for l in en th; do
  $T/qr.exe "https://ghostrelay.link/$l/#download" > $I/get-$l.svg
  python -X utf8 tools/shots/share.py $l > $T/$l.html
  "/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe" --headless=new --disable-gpu --hide-scrollbars --allow-file-access-from-files --user-data-dir="$(cygpath -w $T/edge)" --window-size=1200,630 --screenshot="$(cygpath -w $T/$l.png)" "file:///$(cygpath -m $T/$l.html)" 2>/dev/null
  ffmpeg -nostdin -v error -y -i $T/$l.png -vf "crop=1200:630:0:0,format=rgb24" -compression_level 9 -pred mixed $I/share-$l.png
done
