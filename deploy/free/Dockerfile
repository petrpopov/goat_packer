FROM nginx:stable-alpine
COPY nginx.conf traffic.conf /etc/nginx/
COPY site /site
USER nginx
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=4s --retries=3 CMD wget -q -O /dev/null http://127.0.0.1:8080/health || exit 1
ENTRYPOINT ["nginx", "-g", "daemon off;"]
