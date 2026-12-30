# El sitio de telesintesis. Se construye desde la RAÍZ del repositorio (la
# referencia sale de su docs/MANUAL.md):
#
#   docker build -f website/Dockerfile -t telesintesis-web .
#   docker run --rm -p 8080:8080 telesintesis-web
FROM node:22-alpine
WORKDIR /app/website
COPY website/package.json website/package-lock.json ./
RUN npm ci --omit=dev --no-audit --no-fund
COPY website/ ./
COPY docs/MANUAL.md /app/docs/MANUAL.md
ENV NODE_ENV=production HOST=0.0.0.0 PORT=8080
EXPOSE 8080
USER node
CMD ["node", "server.js"]
