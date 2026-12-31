#!/bin/bash
# Uploads a file or a folder to another PC. Certificates are taken from $CERTS or the current folder.
#   upload.sh [-p] <file or folder> <PC:port> [folder on that PC, by default its Downloads]
# -p keeps permissions, only for Linux PCs. Doesn't work with the curl of Windows, use WSL there.
set -euo pipefail

permissions=
if [ "${1:-}" = -p ]; then permissions=1; shift; fi
source=${1%/} pc=$2 target=${3:+${3%/}/}
certs=${CERTS:-.}

cd_to=$(dirname "$source") name=$(basename "$source")
certs=$(realpath "$certs")
cd "$cd_to"

args=()
add() { # <content for curl> <path on that PC> <local path>
  local headers=
  if [ "$permissions" ]; then headers=";headers=\"X-File-Mode: $(stat -c %a "$3")\""; fi
  args+=(-F "files=$1;filename=\"$2\"$headers")
}
while IFS= read -r file; do add "@\"$file\"" "$target$file" "$file"; done < <(find "$name" -type f)
while IFS= read -r folder; do add "" "$target$folder/" "$folder"; done < <(find "$name" -type d -empty)

curl -sS -k --cert "$certs/cert.pem" --key "$certs/key.pem" "${args[@]}" "https://$pc/file"
echo
