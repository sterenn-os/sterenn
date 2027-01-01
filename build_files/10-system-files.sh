#!/usr/bin/bash
# Copy Homebrew's files (ublue-os/brew), then ours (system_files). Some of ours
# come from other projects: copied-files.txt.
set -euox pipefail

# Each of Homebrew's files with the start of its hash: a weekly update that
# changes one fails 99-tests.sh until it has had a look (build_files/image-diff).
# Its archive, which changes with each version, aside.
set +x
mkdir -p /tmp/image-state
(cd /ctx/system_files/brew && find . ! -type d ! -name homebrew.tar.zst -printf '%P\n') \
    | while read -r file; do
        echo "brew /${file} $(sha256sum < "/ctx/system_files/brew/${file}" | cut -c1-12)"
    done | LC_ALL=C sort > /tmp/image-state/brew
set -x

cp -a /ctx/system_files/brew/. /
# Only Sterenn OS's avatars in the profile picture folder
rm -rf /usr/share/pixmaps/faces
cp -a /ctx/system_files/sterenn/. /
# The six apps with a window are one program (built in
# Containerfile.helpers): each app is a link to it, whose name tells the
# program which app to run (build_files/first_steps/src/multicall.rs)
for app in sterenn-tour sterenn-tools sterenn-parental-controls sterenn-sky sterenn-capsule \
    sterenn-downloads; do
    ln -sf sterenn-apps "/usr/libexec/${app}"
done
# The wallpaper of the Sterenn Dark and Sterenn Light constellations (theme
# bundles written by build_files/theme): our per-theme default
for mode in Dark Light; do
    install -D -m 0644 "/usr/share/cosmic/com.system76.CosmicBackground.${mode}/v1/all" \
        "/usr/share/cosmic/com.system76.CosmicThemeBundle.sterenn-${mode,,}.Background/v1/base"
done

# The guide as it is now, one page per language, for a computer without
# internet (sterenn-docs)
python3 -I /ctx/website/guide/one_page.py /usr/share/sterenn/guide

# Root's shells run nothing of a child's Homebrew, whose folder is root's
# (sterenn-parental-helper)
sed -i '1a test -O /home/linuxbrew && test "$(id -u)" = 0 && return' \
    /etc/profile.d/brew.sh /etc/profile.d/brew-bash-completion.sh /usr/share/fish/vendor_conf.d/ublue-brew.fish

# No Homebrew usage statistics (brew sends them unless told not to), for
# every shell: brew reads /etc/homebrew/brew.env itself. Appended, as the
# brew image may ship its own settings in that file.
install -d /etc/homebrew
grep -qsx 'HOMEBREW_NO_ANALYTICS=1' /etc/homebrew/brew.env \
    || echo 'HOMEBREW_NO_ANALYTICS=1' >>/etc/homebrew/brew.env

# Only accept key-signed Sterenn OS images (cosign.pub, signed by build.yml).
# The scope is the whole namespace, so that switching between sterenn and
# sterenn-nvidia is verified too. Red Hat's images are checked as Fedora does,
# with the keys that containers-common brings.
IMAGE="ghcr.io/${IMAGE_VENDOR}"
jq --arg image "$IMAGE" --slurpfile fedora /usr/share/containers/policy.json \
    'del(.transports.docker[$image + "/sterenn"])
    | .transports.docker += ($fedora[0].transports.docker
        | {"registry.access.redhat.com", "registry.redhat.io"})
    | .transports.docker[$image] = [{
    "type": "sigstoreSigned",
    "keyPath": "/etc/pki/containers/sterenn.pub",
    "signedIdentity": {"type": "matchRepository"}
}]' /etc/containers/policy.json > /tmp/policy.json
mv /tmp/policy.json /etc/containers/policy.json
mkdir -p /etc/containers/registries.d
cat > /etc/containers/registries.d/sterenn.yaml <<EOF
docker:
  ${IMAGE}:
    use-sigstore-attachments: true
EOF

