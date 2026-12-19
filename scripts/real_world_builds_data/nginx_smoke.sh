#!/bin/sh
# Serve files with the nginx just built (objs/nginx, from the source tree,
# the current directory) on the loopback interface and fetch them: a static
# file, its gzip form, a regex rewrite (PCRE2), a 404 and a proxied request.
# Prints `ok NAME` or `FAIL NAME` per check.
set -u
t=$TMPDIR/nginx-smoke
mkdir -p "$t/html/sub" "$t/logs" "$t/conf"
i=0
while [ $i -lt 200 ]; do echo "line $i of the static file served by nginx"; i=$((i + 1)); done > "$t/html/index.html"
echo "inner" > "$t/html/sub/inner.txt"
cp conf/mime.types "$t/conf/"
cat > "$t/conf/nginx.conf" <<CONF
worker_processes 2;
error_log logs/error.log;
pid logs/nginx.pid;
events { worker_connections 64; }
http {
  include mime.types;
  access_log logs/access.log;
  gzip on; gzip_types text/plain text/html; gzip_min_length 10;
  server {
    listen 127.0.0.1:18081;
    root html;
    rewrite ^/r/(\w+)/(\w+)\$ /\$1/\$2.txt last;
    location /up/ { proxy_pass http://127.0.0.1:18082/; }
  }
  server { listen 127.0.0.1:18082; root html/sub; }
}
CONF
check() { if [ "$2" = "$3" ]; then echo "ok $1"; else echo "FAIL $1: got [$2] want [$3]"; fi; }
objs/nginx -p "$t" -c conf/nginx.conf -t 2>&1 && echo "ok config-test" || echo "FAIL config-test"
objs/nginx -p "$t" -c conf/nginx.conf || { echo "FAIL start"; cat "$t/logs/error.log"; exit 1; }
sleep 1
url=http://127.0.0.1:18081
# Each request gives up after 10 seconds rather than hanging the step.
curl() { command curl --max-time 10 "$@"; }
check static "$(curl -s $url/index.html | cksum)" "$(cksum < "$t/html/index.html")"
check gzip "$(curl -s -H 'Accept-Encoding: gzip' $url/index.html | gzip -dc | cksum)" "$(cksum < "$t/html/index.html")"
check gzip-header "$(curl -s -o /dev/null -w '%{size_download}' -H 'Accept-Encoding: gzip' $url/index.html | awk '{print ($1 < 2000)}')" 1
check rewrite "$(curl -s $url/r/sub/inner)" inner
check not-found "$(curl -s -o /dev/null -w '%{http_code}' $url/missing)" 404
check proxy "$(curl -s $url/up/inner.txt)" inner
objs/nginx -p "$t" -c conf/nginx.conf -s quit
sleep 1
grep -E '\[(alert|emerg|crit)\]' "$t/logs/error.log" && echo "FAIL error-log" || echo "ok error-log"
