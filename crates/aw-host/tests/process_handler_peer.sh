# Fixed-shape ABI 3 fixture; never polls or ACKs Events.
IFS= read -r hello || exit 1
printf '{"v":3,"id":"h:1","ok":true,"result":%s}\n' "$1"
IFS= read -r root || exit 1
case "$root" in *'"receipt":"ehr_'*) ;; *) exit 1;; esac
if [ "$2" = wait ]; then IFS= read -r ignored; else printf '%s\n' '{"v":3,"id":"h:2","ok":true,"result":"received"}'; fi
