#!/usr/bin/bash
# Sets the AI assistant up for real, as Control Center does, with a small
# model: Homebrew moves llmman, Goose and linux-mcp-server on its own, so
# this checks that today's versions still work with
# /usr/libexec/sterenn-ai-assistant. Then asks the model a question through
# Goose, and checks that the model server answers no one without the key.
# Before, that the models to pick are still there and as big as we say.
#
# Usage: tests/check-ai-assistant.sh
# Needs: Homebrew, skopeo, 4 GB of disk and the network. It installs what the
# assistant installs, for this account.
set -euo pipefail
trap 'echo "::error::Command failed at line ${LINENO}: ${BASH_COMMAND}"' ERR

MODEL="qwen3.5:0.8b-q4_K_M@sha256:c79710b7d88c28b336604a61b12586b2009f440ce45c9041c8a0d1814a4ace16"
SERVER=http://127.0.0.1:17434
BREW_PREFIX=/home/linuxbrew/.linuxbrew
ASSISTANT="$(realpath "$(dirname "$0")/../system_files/usr/libexec/sterenn-ai-assistant")"

work="$(mktemp -d)"
# (the server is stopped already when all went well)
trap 'if [[ -f "${work}/server" ]]; then kill "$(< "${work}/server")" 2>/dev/null || true; fi; rm -rf "${work}"' EXIT
fail() { echo "::error::AI assistant: $*"; tail -n 40 "${work}/server.log" 2>/dev/null; exit 1; }

# A home of its own. Homebrew's programs where they are, but for the window:
# Goose's command line reads the same settings
export HOME="${work}/home" ASSISTANT work
unset XDG_STATE_HOME XDG_DATA_HOME XDG_CONFIG_HOME
export STERENN_BREW_PREFIX="${work}/brew" LLMMAN_CONTEXT_LENGTH=32768 XDG_RUNTIME_DIR="${work}/run"
mkdir -p "${HOME}" "${XDG_RUNTIME_DIR}" "${work}/brew/bin" "${work}/stubs"
for program in brew llmman linux-mcp-server; do
    printf '#!/usr/bin/bash\nexec %s/bin/%s "$@"\n' "${BREW_PREFIX}" "${program}" > "${work}/brew/bin/${program}"
done
cat > "${work}/brew/bin/goose-desktop" <<'EOS'
#!/usr/bin/bash
goose="$(dirname "$(readlink -f /home/linuxbrew/.linuxbrew/bin/goose-desktop)")/resources/bin/goose"
# (naming the session asks the model a second question at the same time)
export GOOSE_DISABLE_SESSION_NAMING=true
exec timeout 240 "${goose}" run --no-session --max-turns 3 \
    -t "Do not use a tool. What is the capital of France? Answer with one word."
EOS
# The service, as a plain process
cat > "${work}/stubs/systemctl" <<'EOS'
#!/usr/bin/bash
case "$*" in
    *disable*) kill "$(< "${work}/server")" ;;
    *start*)
        kill -0 "$(cat "${work}/server" 2>/dev/null)" 2>/dev/null && exit 0
        setsid "${ASSISTANT}" serve > "${work}/server.log" 2>&1 &
        echo $! > "${work}/server" ;;
esac
EOS
chmod +x "${work}/brew/bin/"* "${work}/stubs/systemctl"
export PATH="${work}/stubs:${PATH}"

# The models to pick, by the digest that downloads, on Docker Hub (ai.rs)
models="$(dirname "$0")/../build_files/first_steps/src/ai.rs"
checked=0
while read -r reference download; do
    manifest="$(skopeo inspect --raw --retry-times 3 "docker://docker.io/ai/${reference/:*@/@}")" \
        || fail "${reference} is no longer on Docker Hub: pick another one (ai.rs)"
    download="${download//_/}"
    size="$(jq '[.layers[].size] | add' <<<"${manifest}")"
    echo "${reference%%@*}: ${size} bytes to download"
    # (said to a tenth of a GB)
    (( size > download - 50000000 && size < download + 50000000 )) \
        || fail "${reference} is ${size} bytes to download, not ${download} (ai.rs)"
    checked=$((checked + 1))
done < <(sed -n '/^pub const MODELS/,/^];/p' "${models}" \
    | sed -nE 's/^ *reference: "(.*)",$/\1/p; s/^ *download: ([0-9_]+),$/\1/p' | paste -d ' ' - -)
(( checked > 0 && checked == $(grep -c '^    Model {$' "${models}") )) || fail "${checked} of the models to pick were checked (ai.rs)"

echo "Setting the assistant up, with ${MODEL%%@*}"
"${ASSISTANT}" setup "${MODEL}" || fail "the setup did not finish"
grep -qx step=ready "${HOME}/.local/state/sterenn-ai/state" || fail "the setup does not say it is ready"
"${BREW_PREFIX}/bin/brew" list --versions llmman linux-mcp-server goose-linux || true

status() { curl -s -o /dev/null -w '%{http_code}' --max-time 10 "$@"; }
for path in /api/tags /v1/models /llmman/shell; do
    [[ "$(status "${SERVER}${path}")" == 401 ]] || fail "${path} answers without the key"
done
[[ "$(status -X DELETE -d "{\"model\":\"${MODEL}\"}" "${SERVER}/api/delete")" == 401 ]] \
    || fail "a model can be deleted without the key"

# A model this small can call the same tool over and over instead of
# answering, so it gets a few tries
echo "Asking it, through Goose"
answered=false
for try in 1 2 3 4; do
    answer="$("${ASSISTANT}" open 2>&1)" || echo "Try ${try}: Goose ended with an error or ran out of time"
    echo "${answer}"
    if grep -qi paris <<<"${answer}"; then answered=true; break; fi
done
"${answered}" || fail "no answer from the model"

"${ASSISTANT}" remove || fail "it could not be removed"
[[ ! -e "${HOME}/.local/state/sterenn-ai" && ! -e "${XDG_RUNTIME_DIR}/sterenn-ai" ]] || fail "Remove left its files"
echo "The AI assistant works"
