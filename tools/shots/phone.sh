# helpers for the emulator
export MSYS_NO_PATHCONV=1
S=$(cygpath "$TEMP")/ghosting-shots; mkdir -p "$S"
A="$HOME/AppData/Local/Android/Sdk/platform-tools/adb.exe -s emulator-5554"
ui(){ $A shell uiautomator dump /sdcard/u.xml >/dev/null 2>&1; $A shell cat /sdcard/u.xml | python -X utf8 -c "
import sys,re
for m in re.finditer(r'<node [^>]*>',sys.stdin.read()):
    n=m[0];g=lambda k:re.search(k+'=\"([^\"]*)\"',n)[1]
    t=g('text') or g('content-desc')
    b=list(map(int,re.findall(r'\d+',g('bounds'))))
    e=' [EDIT]' if 'EditText' in g('class') else ''
    if t or e: print((b[0]+b[2])//2,(b[1]+b[3])//2,t[:90]+e)
"; }
tap(){ $A shell input tap $1 $2; sleep ${3:-1}; }
# tap by text
tt(){ p=$(ui | awk -v t="$1" '{x=$1;y=$2;$1=$2="";sub(/^  */,"");if($0==t||(index($0,t)==1&&f=="")){f=x" "y; if($0==t){print f;exit}}}END{}' ); [ -z "$p" ] && p=$(ui | grep -F "$1" | head -1 | cut -d' ' -f1,2); [ -z "$p" ] && { echo "no '$1'"; return 1; }; tap $p ${2:-1}; }
shot(){ $A exec-out screencap -p > $S/$1.png; }
