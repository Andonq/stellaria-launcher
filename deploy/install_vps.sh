#!/usr/bin/env bash
set -euo pipefail

PUBLIC_IP="${STELLARIA_PUBLIC_IP:-34.118.26.53}"
INSTALL_DIR="/opt/stellaria"

if [[ "$(id -u)" -ne 0 ]]; then
  echo "Run as root: sudo bash install_vps.sh"
  exit 1
fi

echo "==> Checking memory / swap..."
TOTAL_MB=$(awk '/MemTotal/ {print int($2/1024)}' /proc/meminfo)
if [[ "${TOTAL_MB}" -lt 2200 ]] && ! swapon --show | grep -q '/swapfile'; then
  echo "==> Low RAM (${TOTAL_MB} MB), creating 1.5 GB /swapfile..."
  fallocate -l 1536M /swapfile || dd if=/dev/zero of=/swapfile bs=1M count=1536 status=none
  chmod 600 /swapfile
  mkswap /swapfile >/dev/null
  swapon /swapfile
  grep -q '^/swapfile ' /etc/fstab || echo '/swapfile none swap sw 0 0' >> /etc/fstab
fi

echo "==> Installing prerequisites (git, curl, docker)..."
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq git curl ca-certificates openssl >/dev/null

if ! command -v docker >/dev/null 2>&1; then
  curl -fsSL https://get.docker.com | sh
fi
systemctl enable --now docker >/dev/null 2>&1 || true

echo "==> Syncing repository in ${INSTALL_DIR}..."
if [[ -d "${INSTALL_DIR}/.git" ]]; then
  git -C "${INSTALL_DIR}" fetch --all --prune
  git -C "${INSTALL_DIR}" reset --hard origin/main
else
  git clone https://github.com/Andonq/stellaria-launcher.git "${INSTALL_DIR}"
fi

cd "${INSTALL_DIR}"

if [[ ! -f .env ]]; then
  ADMIN_PASS=$(openssl rand -hex 8)
  cat > .env <<EOF
STELLARIA_PUBLIC_URL=http://${PUBLIC_IP}:8765
STELLARIA_ADMIN_USER=admin
STELLARIA_ADMIN_PASS=${ADMIN_PASS}
EOF
  chmod 600 .env
  echo "==> Generated new admin credentials in ${INSTALL_DIR}/.env"
else
  echo "==> Keeping existing ${INSTALL_DIR}/.env"
fi

if command -v ufw >/dev/null 2>&1 && ufw status | grep -q "Status: active"; then
  ufw allow 8765/tcp >/dev/null 2>&1 || true
fi

echo "==> Building & starting Stellaria Server (this takes 2-5 min first time)..."
docker compose up -d --build

echo ""
echo "=========================================="
echo " Stellaria Server is running!"
grep -E '^(STELLARIA_PUBLIC_URL|STELLARIA_ADMIN_USER|STELLARIA_ADMIN_PASS)=' .env
echo " Admin Panel: http://${PUBLIC_IP}:8765/admin"
echo " Health Check: http://${PUBLIC_IP}:8765/api/health"
echo "=========================================="
