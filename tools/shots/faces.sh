# faces.sh: draws the profile pictures into $S/art, and the website's small ones. show.sh runs it; D is this folder.
python -X utf8 "$D/faces.py" > "$S/faces.html"
"/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe" --headless=new --disable-gpu --hide-scrollbars --user-data-dir="$(cygpath -w "$S/edge")" --window-size=2048,512 --screenshot="$(cygpath -w "$S/faces.png")" "file:///$(cygpath -m "$S/faces.html")" 2>/dev/null
x=0; for n in a b c d; do
    ffmpeg -nostdin -v error -y -i "$S/faces.png" -vf "crop=512:512:$x:0,scale=384:384:flags=lanczos" "$S/art/$n.png"
    ffmpeg -nostdin -v error -y -i "$S/faces.png" -vf "crop=512:512:$x:0,scale=224:224:flags=lanczos" -c:v libwebp -quality 88 "$D/../../web/static/img/face-$n.webp"
    x=$((x+512))
done
