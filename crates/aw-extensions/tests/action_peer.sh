# Fixed-shape disposable peer for actions.rs; not a general JSON parser.
record() { if [ -n "${2:-}" ]; then printf '%s' "$1" >> "$2" || exit 1; fi; }
record S "${2:-}"
IFS= read -r hello || exit 1
record D "${2:-}"
printf '{"v":3,"id":"h:1","ok":true,"result":%s}\n' "$1"
previous=absent
while IFS= read -r root; do
    record I "${2:-}"
    scope=${root#*'"invocation":"'}; scope=${scope%%\"*}
    host=${root#*'"id":"'}; host=${host%%\"*}
    key=tone
    reqid=c:1
    case $root in
        *'"input":{"prompt":'*)
            printf '{"v":3,"id":"%s","ok":true,"result":"allow"}\n' "$host"; continue;;
        *'"input":"trailing-output"'*|*'"input":"late-output"'*)
            # Only the first result belongs to an actual callback. Delay the
            # second frame past the idle probe without taking the next ID.
            extra="h:$((${host#h:} + 1))"
            printf '{"v":3,"id":"%s","ok":true,"result":"original"}\n' "$host"
            case $root in *'"input":"late-output"'*) IFS= read -r ignored || exit 1;; esac
            printf '{"v":3,"id":"%s","ok":true,"result":"unsolicited"}\n' "$extra"
            continue;;
        *'"input":"exit-without-reply"'*) exit 0;;
        *'"input":"wait"'*) IFS= read -r ignored; exit 1;;
        *'"input":"stale"'*) scope=$previous;;
        *'"input":"other"'*) key=private;;
        *'"input":"unknown"'*) printf '{"v":3,"id":"%s","ok":false,"error":"unknown_outcome"}\n' "$host"; continue;;
    esac
    previous=$scope
    ask() { printf '{"v":3,"id":"%s","method":"ctx.settings.get","params":{"invocation":"%s","key":"%s"}}\n' "$reqid" "$scope" "$key"; }
    case $root in
        *'"input":"state-'*)
            method=get key=count seq=0 value=8
            case $root in
                *'"input":"state-other"'*) key=private;;
                *'"input":"state-lost"'*) method=append; seq=1; value=9;;
                *'"input":"state-invalid"'*) method=append; value='"not-a-counter"';;
                *'"input":"state-append"'*) method=append;;
            esac
            if [ "$method" = append ]; then
                printf '{"v":3,"id":"c:1","method":"ctx.state.append","params":{"invocation":"%s","key":"%s","value":%s,"expected_seq":"%s"}}\n' "$scope" "$key" "$value" "$seq"
            else
                printf '{"v":3,"id":"c:1","method":"ctx.state.get","params":{"invocation":"%s","key":"%s"}}\n' "$scope" "$key"
            fi
            IFS= read -r reply || exit 1
            case "$root:$reply" in *'"input":"state-lost"'*'"seq":"2"'*) exit 0;; esac
            case "$reply" in
                *'"ok":false,"error":"permission_denied"'*) result=denied;;
                *'"ok":false,"error":"conflict"'*) result=conflict;;
                *'"ok":false,"error":"invalid_argument"'*) result=invalid;;
                *'"ok":true'*'"key":"count","seq":"0","value":null'*) result=absent;;
                *'"ok":true'*'"key":"count","seq":"1","value":8'*) result=present;;
                *'"ok":true'*'"key":"count","seq":"1"}'*) result=appended;;
                *) exit 1;;
            esac
            printf '{"v":3,"id":"%s","ok":true,"result":"%s"}\n' "$host" "$result"; continue;;
        *'"input":"review"'*)
            model=hidden
            for reqid in c:1 c:2; do
                printf '{"v":3,"id":"%s","method":"ctx.models.select","params":{"invocation":"%s","model":"%s"}}\n' "$reqid" "$scope" "$model"
                IFS= read -r reply || exit 1
                case $reply in *'"ok":false,"error":"permission_denied"'*) :;; *) exit 1;; esac
                model=review
            done
            printf '{"v":3,"id":"%s","ok":true,"result":"review"}\n' "$host"; continue;;
        *'"input":"work"'*)
            printf '{"v":3,"id":"c:1","method":"ctx.models.select","params":{"invocation":"%s","model":"work"}}\n' "$scope"
            IFS= read -r reply || exit 1
            exit 0;;
        *'"input":"substitute-pin"'*)
            pins='[{"owner":"metrics","role":"tool","id":"count","revision":"r1","contract_version":1}]'
            for reqid in c:1 c:2; do
                printf '{"v":3,"id":"%s","method":"ctx.tools.set_visible","params":{"invocation":"%s","tools":%s}}\n' "$reqid" "$scope" "$pins"
                IFS= read -r reply || exit 1
                case $reply in *'"ok":false,"error":"permission_denied"'*) :;; *) exit 1;; esac
                pins='[]'
            done
            printf '{"v":3,"id":"%s","ok":true,"result":"denied"}\n' "$host"; continue;;
        *'"input":"nest"'*)
            depth=${root#*'"depth":'}; depth=${depth%%[!0-9]*}
            calls=${root#*'"nested_calls":'}; calls=${calls%%[!0-9]*}
            ms=${root#*'"remaining_ms":'}; ms=${ms%%[!0-9]*}
            [ "$ms" -le 5000 ] || exit 1
            printf '{"v":3,"id":"c:1","method":"ctx.ui.notify","params":{"invocation":"%s","text":"Ready"}}\n' "$scope"
            IFS= read -r reply || exit 1
            case "$reply" in *'"receipt":"displayed"'*) :;; *) exit 1;; esac
            printf '{"v":3,"id":"%s","ok":true,"result":"%s:%s"}\n' "$host" "$depth" "$calls"; continue;;
        *'"input":"notify-twice"'*)
            for reqid in c:1 c:2; do
                printf '{"v":3,"id":"%s","method":"ctx.ui.notify","params":{"invocation":"%s","text":"Ready"}}\n' "$reqid" "$scope"
                IFS= read -r reply || exit 1
                case "$reqid:$reply" in
                    c:1:*'"id":"c:1","ok":true'*'"receipt":"displayed"'*) :;;
                    c:2:*'"id":"c:2","ok":false,"error":"permission_denied"'*) :;;
                    *) exit 1;;
                esac
            done
            printf '{"v":3,"id":"%s","ok":true,"result":"once"}\n' "$host"; continue;;
        *'"input":"registered"'*|*'"input":"callable"'*|*'"input":"visible"'*) method=${root#*'"input":"'}; method=${method%%\"*}; printf '{"v":3,"id":"c:1","method":"ctx.tools.%s","params":{"invocation":"%s"}}\n' "$method" "$scope";;
        *'"input":"set-visible"'*) printf '{"v":3,"id":"c:1","method":"ctx.tools.set_visible","params":{"invocation":"%s","tools":[]}}\n' "$scope";;
        *'"input":"models-read"'*|*'"input":"mixed-budget"'*) printf '{"v":3,"id":"c:1","method":"ctx.models.read","params":{"invocation":"%s"}}\n' "$scope";;
        *'"input":"models-select"'*) printf '{"v":3,"id":"c:1","method":"ctx.models.select","params":{"invocation":"%s","model":"review"}}\n' "$scope";;
        *) ask;;
    esac
    IFS= read -r reply || exit 1
    case $root in
        *'"input":"mixed-budget"'*)
            case $reply in *'"id":"c:1","ok":true'*'"invocation":"'"$scope"'","models":["model"],"selected":"model"'*) :;; *) exit 1;; esac
            printf '{"v":3,"id":"c:2","method":"ctx.tools.registered","params":{"invocation":"%s"}}\n' "$scope"
            IFS= read -r ignored; exit 1;;
        *'"input":"duplicate"'*) ask; IFS= read -r ignored; exit 1;;
        *'"input":"over-budget"'*)
            case $reply in *'"id":"c:1","ok":false,"error":"permission_denied"'*) :;; *) exit 1;; esac
            reqid=c:2; ask; IFS= read -r ignored; exit 1;;
        *'"input":"bad-result"'*)
            case $reply in *'"id":"c:1","ok":true'*) :;; *) exit 1;; esac
            printf '{"v":3,"id":"%s","ok":true,"result":99}\n' "$host"; continue;;
    esac
    case $reply in
        *'"id":"c:1","ok":true'*'"invocation":"'"$scope"'","key":"tone","value":"brief"'*)
            printf '{"v":3,"id":"%s","ok":true,"result":"brief"}\n' "$host";;
        *'"id":"c:1","ok":false,"error":"permission_denied"'*)
            printf '{"v":3,"id":"%s","ok":false,"error":"permission_denied"}\n' "$host";;
        *) exit 1;;
    esac
done
