# Cuts sheet.png (the artwork, 3 x 2) into assets/stickers/*.png. A thin dark edge keeps the light ghost visible on a light chat.
cd "$(dirname "$0")"; out=../../assets/stickers; mkdir -p $out; i=0
for m in boo wink love laugh sad surprised; do
    # left and top of each drawing in its 512 x 512 cell, so that the ghost sits at the same place in all of them
    set -- $(echo "80 60 51 60 18 60 80 5 50 10 23 12" | cut -d' ' -f$((i * 2 + 1)),$((i * 2 + 2)))
    x=$((i % 3 * 512 + $1)); y=$((i / 3 * 512 + $2))
    ffmpeg -nostdin -v error -y -i sheet.png -filter_complex "format=rgba,crop=min(432\,iw-$x):432:$x:$y,pad=432:432:0:0:color=0x00000000,pad=440:440:4:4:color=0x00000000,split[a][b];
        [b]alphaextract,dilation,dilation,dilation,gblur=sigma=0.8,lut=y=val*0.42[m];color=0x23262B:440x440,format=rgba[c];[c][m]alphamerge[edge];[edge][a]overlay=format=auto:shortest=1" -frames:v 1 -pix_fmt rgba $out/$m.png
    i=$((i + 1))
done
