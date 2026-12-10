#!/bin/sh
# Downloads this month's DB-IP Lite country and ASN databases into
# crates/springtail-core/data/geo/. DB-IP Lite is CC BY 4.0: credit "IP Geolocation by DB-IP"
# (https://db-ip.com). Run monthly; DB-IP publishes a new Lite release each month.
# Usage: scripts/update-geo.sh [YYYY-MM]
set -eu
month="${1:-$(date -u +%Y-%m)}"
dir="$(cd "$(dirname "$0")/.." && pwd)/crates/springtail-core/data/geo"
mkdir -p "$dir"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
for kind in country asn; do
    curl -fsSL -o "$tmp/$kind.mmdb.gz" "https://download.db-ip.com/free/dbip-$kind-lite-$month.mmdb.gz"
    gunzip "$tmp/$kind.mmdb.gz"
    mv "$tmp/$kind.mmdb" "$dir/dbip-$kind-lite.mmdb"
done
cat > "$dir/SOURCE.md" <<MD
# Bundled IP geolocation databases

| File | Source | Release | Licence |
|---|---|---|---|
| \`dbip-country-lite.mmdb\` | DB-IP "IP to Country Lite" (https://db-ip.com/db/lite.php) | $month | CC BY 4.0 |
| \`dbip-asn-lite.mmdb\` | DB-IP "IP to ASN Lite" (https://db-ip.com/db/lite.php) | $month | CC BY 4.0 |

IP Geolocation by DB-IP (https://db-ip.com). Updated with \`scripts/update-geo.sh\`.
MD
echo "updated DB-IP Lite databases to $month in $dir"
