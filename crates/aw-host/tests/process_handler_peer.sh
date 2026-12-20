# Fixed-shape ABI 3 fixture; never polls or ACKs Events.
reply() {
    host=${1#*'"id":"'}; host=${host%%\"*}
    printf '{"v":3,"id":"%s",%s}\n' "$host" "$2"
}
IFS= read -r hello || exit 1
printf '{"v":3,"id":"h:1","ok":true,"result":%s}\n' "$1"
IFS= read -r root || exit 1
case "$root" in *'"receipt":"ehr_'*) ;; *) exit 1;; esac
if [ "$2" = wait ]; then IFS= read -r ignored; exit; fi
reply "$root" '"ok":true,"result":"received"'
if [ "$2" = close-output ]; then
    exec >&-
    IFS= read -r ignored
    exit
fi
if [ "$2" = pair ]; then
    case "$root" in *'"role":"event_handler","id":"first"'*) ;; *) exit 1;; esac
    IFS= read -r second || exit 1
    case "$second" in *'"id":"h:'*'"role":"event_handler","id":"second"'*'"receipt":"ehr_'*) ;; *) exit 1;; esac
    reply "$second" '"ok":true,"result":"received"'
    IFS= read -r ignored
fi
if [ "$2" = mixed ]; then
    IFS= read -r action || exit 1
    case "$action" in *'"id":"h:'*'"role":"action"'*) ;; *) exit 1;; esac
    reply "$action" '"ok":false,"error":"unknown_outcome"'
    IFS= read -r ignored
fi
