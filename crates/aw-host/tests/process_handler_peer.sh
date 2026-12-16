# Fixed-shape ABI 3 fixture; never polls or ACKs Events.
IFS= read -r hello || exit 1
printf '{"v":3,"id":"h:1","ok":true,"result":%s}\n' "$1"
IFS= read -r root || exit 1
case "$root" in *'"receipt":"ehr_'*) ;; *) exit 1;; esac
if [ "$2" = wait ]; then IFS= read -r ignored; exit; fi
printf '%s\n' '{"v":3,"id":"h:2","ok":true,"result":"received"}'
if [ "$2" = close-output ]; then
    exec >&-
    IFS= read -r ignored
    exit
fi
if [ "$2" = pair ]; then
    case "$root" in *'"role":"event_handler","id":"first"'*) ;; *) exit 1;; esac
    IFS= read -r second || exit 1
    case "$second" in *'"id":"h:3"'*'"role":"event_handler","id":"second"'*'"receipt":"ehr_'*) ;; *) exit 1;; esac
    printf '%s\n' '{"v":3,"id":"h:3","ok":false,"error":"unknown_outcome"}'
    IFS= read -r ignored
fi
if [ "$2" = mixed ]; then
    IFS= read -r action || exit 1
    case "$action" in *'"id":"h:3"'*'"role":"action"'*) ;; *) exit 1;; esac
    printf '%s\n' '{"v":3,"id":"h:3","ok":false,"error":"unknown_outcome"}'
    IFS= read -r ignored
fi
