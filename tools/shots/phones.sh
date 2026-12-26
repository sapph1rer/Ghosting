# phones.sh th|en : made-up profile onto the emulator, then the five pictures. Needs a debug relay on this PC and the emulator in English
. "$(dirname "$0")/phone.sh"; l=$1
[ $l = th ] && { G=ทริปเชียงใหม่; W=มะลิ; SET=ตั้งค่า; P=ความเป็นส่วนตัว; LOOK=การแสดงผล; C=ธีมแชท; } || { G="Mountain trip"; W=Mia; SET=Settings; P=Privacy; LOOK=Appearance; C="Chat theme"; }
d=$(cat $S/last_$l); t=$(date +%s); k=$S/pk_$l$t; mkdir -p $k; cp -r $d/phone/ghosting.db $d/ghosting.files $k/; tar -C $k -cf $S/pk.tar ghosting.db ghosting.files
$A shell am force-stop app.ghosting
# A new app blocks screenshots until told otherwise.
$A shell "run-as app.ghosting sh -c 'mkdir -p shared_prefs; f=shared_prefs/settings.xml; grep -q block_screenshots \$f 2>/dev/null || echo \"<map><boolean name=\\\"block_screenshots\\\" value=\\\"false\\\" /></map>\" > \$f'"
$A shell "run-as app.ghosting sh -c 'mkdir -p old/$t; mv files/ghosting.* old/$t/; mv shared_prefs/open_key.xml shared_prefs/biometric.xml old/$t/ 2>/dev/null'"
$A push $(cygpath -m $S/pk.tar) /data/local/tmp/pk.tar >/dev/null; $A shell "run-as app.ghosting sh -c 'cd files && tar xf /data/local/tmp/pk.tar'"
$A shell "settings put global sysui_demo_allowed 1; settings put system time_12_24 24; cmd uimode night yes; cmd locale set-app-locales app.ghosting --locales $l; for c in 'enter' 'clock -e hhmm 2308' 'battery -e level 100 -e plugged false' 'network -e wifi show -e level 4 -e mobile hide' 'notifications -e visible false'; do am broadcast -a com.android.systemui.demo -e command \$c >/dev/null; done; am start -n app.ghosting/.MainActivity >/dev/null"; sleep 4
tap 540 1402 1; $A shell "input text 'correct%shorse'"; $A shell input keyevent 66; sleep 10
row(){ tap $(ui | grep -F "$1" | awk '$2>800' | head -1 | cut -d' ' -f1,2) 2.5; }
shot s_${l}1; row "$G"; shot s_${l}2; $A shell input keyevent 4; sleep 1; row "$W"; shot s_${l}3; $A shell input keyevent 4; sleep 1
tt "$SET" 1.5; tt "$P" 1.5; shot s_${l}5; $A shell input keyevent 4; sleep 1; tt "$LOOK" 1.5; tt "$C" 1.5; shot s_${l}4
cd "$(dirname "$0")/../.."; for n in 1 2 3 4 5; do ffmpeg -nostdin -v error -y -i "$(cygpath -m "$S/s_$l$n.png")" -vf scale=720:1600:flags=lanczos -c:v libwebp -quality 82 web/static/img/phone-$n-$l.webp; done
