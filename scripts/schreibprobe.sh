#!/bin/zsh
# Schreibt mit der gebauten App in leere Testfelder fremder Apps und prüft, was dort ankam. Holt dafür kurz fremde Fenster nach vorn.
# Aufruf: scripts/schreibprobe.sh terminal textedit word chrome-feld chrome-editor chrome-weiter safari-feld firefox-feld
cd "${0:A:h}/.."
app="$PWD/target.nosync/Vellum 2.app"
o="$PWD/target.nosync/schreibprobe"; mkdir -p "$o"; rm -f "$o"/*(N)
mit=$'Heute prüfen wir die Größe von zwei Übungen und schreiben sie auf.\nZweite Zeile\n\nNeuer Absatz Und noch ein Satz.'
# In Terminals und ohne lesbares Feld darf nie ein Umbruch ankommen, er könnte etwas abschicken.
ohne="Heute prüfen wir die Größe von zwei Übungen und schreiben sie auf. Zweite Zeile Neuer Absatz Und noch ein Satz."
probe() { open -n -W -g --stderr "$o/fehler" "$app" --args --schreibprobe "$1" "$o/$2.txt"; cat "$o/$2.txt" "$o/fehler"; rm -f "$o/fehler"; }
gleich() { [[ "$1" == "$soll" ]] && echo "  angekommen: genau gleich" || echo "  angekommen: ANDERS: $1"; }
# Die Testseiten melden, was wirklich ankam: ein Textfeld, ein frei gestalteter Editor und ein Feld, das wie ein Browser-Terminal alles weiterreicht.
python3 - "$o" <<'P' & 
import http.server, sys, os
o = sys.argv[1]
SEITE = """<meta charset=utf-8><title>Vellum Schreibprobe</title>%s<script>
const f=document.querySelector('[data-f]');let t='',nr=0;const weiter=%s;
const melden=()=>fetch('/an',{method:'POST',headers:{nr:++nr},body:weiter?t:(f.value??f.innerText)});
f.addEventListener('keydown',e=>{if(weiter&&e.key=='Backspace'){t=[...t].slice(0,-1).join('');melden()}if(weiter&&e.key=='Enter'){t+='ABGESCHICKT';melden()}});
f.addEventListener('input',e=>{if(weiter){t+=f.value;f.value=''}melden()});
addEventListener('load',()=>f.focus());addEventListener('focus',()=>f.focus())</script>"""
ART = {"/feld": ("<textarea data-f autofocus rows=6 cols=60></textarea>", "false"), "/editor": ("<div data-f contenteditable role=textbox style='min-height:5em;border:1px solid'></div>", "false"),
       "/weiter": ("<textarea data-f autofocus rows=1 cols=9 aria-label='Terminal input'></textarea>", "true")}
class H(http.server.BaseHTTPRequestHandler):
    nr = 0
    def do_GET(s):
        if s.path not in ART: s.send_error(404); return
        H.nr = 0; s.send_response(200); s.send_header("Content-Type", "text/html; charset=utf-8"); s.end_headers(); s.wfile.write((SEITE % ART[s.path]).encode())
    def do_POST(s):
        # Meldungen überholen sich, es zählt die jüngste.
        t, nr = s.rfile.read(int(s.headers["Content-Length"])), int(s.headers["nr"])
        if nr > H.nr: H.nr = nr; open(o + "/web.txt", "wb").write(t)
        s.send_response(204); s.end_headers()
    def log_message(s, *a): pass
http.server.HTTPServer(("127.0.0.1", 8931), H).serve_forever()
P
netz=$!; trap 'kill $netz 2>/dev/null' EXIT
u=http://127.0.0.1:8931
ruhe() { for i in {1..30}; do (( $(ioreg -c IOHIDSystem | awk '/HIDIdleTime/{print int($NF/1e9);exit}') >= 8 )) && return; sleep 1; done; echo "  (nicht ruhig)"; }
for z in $@; do
  # Ein Terminal im Browser zeigt sein Feld immer leer, dort schließt das zweite Diktat ohne Leerzeichen an.
  case $z in *-weiter) soll=${ohne/Absatz Und/AbsatzUnd} ;; terminal|firefox-*) soll=$ohne ;; *) soll=$mit ;; esac
  rm -f "$o/web.txt"; ruhe
  case $z in
    terminal)
      # Ohne Zeilenpuffer landet jede Taste sofort in der Datei, die Rücktaste als Byte 7f.
      printf '#!/bin/zsh\nclear; echo "Vellum Schreibprobe"\nstty -icanon\necho $$ > "%s/tty.pid"\nexec cat > "%s/roh"\n' "$o" "$o" > "$o/probe.command"; chmod +x "$o/probe.command"
      open "$o/probe.command"; sleep 2.5; probe com.apple.Terminal terminal; sleep 0.5
      gleich "$(python3 -c 'import sys
a=[]
for c in open(sys.argv[1],"rb").read().decode():
    a.pop() if c=="\x7f" else a.append(c)
print("".join(a))' "$o/roh")"
      kill "$(cat "$o/tty.pid")" ;;
    textedit)
      war=$(pgrep -x TextEdit); : > "$o/probe-textedit.txt"; open -a TextEdit "$o/probe-textedit.txt"; sleep 2; probe com.apple.TextEdit textedit
      sleep 1; [[ -z $war ]] && kill "$(pgrep -x TextEdit)" ; sleep 1; gleich "$(cat "$o/probe-textedit.txt")" ;;
    chrome-*)
      d=$(mktemp -d); open -na "Google Chrome" --args --user-data-dir="$d" --no-first-run --no-default-browser-check --app="$u/${z#*-}"; sleep 8
      probe com.google.Chrome $z; gleich "$(cat "$o/web.txt")"; pkill -f -- "--user-data-dir=$d" ;;
    firefox-*)
      # Ohne Begrüßung und Hinweisseite, sonst liegt der Fokus dort statt auf der Testseite.
      d=$(mktemp -d); printf 'user_pref("%s", %s);\n' browser.aboutwelcome.enabled false datareporting.policy.dataSubmissionEnabled false browser.startup.homepage_override.mstone '"ignore"' browser.shell.checkDefaultBrowser false termsofuse.bypassNotification true > "$d/user.js"
      open -na Firefox --args -no-remote -profile "$d" "$u/${z#*-}"; sleep 9; probe org.mozilla.firefox $z; sleep 2; gleich "$(cat "$o/web.txt")"; pkill -f -- "$d" ;;
    safari-*) open -a Safari "$u/${z#*-}"; sleep 3; probe com.apple.Safari $z; gleich "$(cat "$o/web.txt")" ;;
    word)
      war=$(pgrep -x "Microsoft Word"); echo > "$o/leer.txt"; textutil -convert docx -output "$o/leer.docx" "$o/leer.txt"; open -a "Microsoft Word" "$o/leer.docx"; sleep 14; probe com.microsoft.Word word
      [[ -z $war ]] && kill "$(pgrep -x 'Microsoft Word')" ;;
  esac
done
