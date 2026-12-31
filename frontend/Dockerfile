# The pages and their proxy. Run with: docker run -e BACKEND_URL=... -p 8080:80
FROM node:22-alpine AS build
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci
COPY . .
RUN npm run build && rm -r dist/.vite

FROM nginx:1.28-alpine
# Some hosts choose the port themselves through PORT.
# TRUSTED_PROXY: see default.conf.template.
ENV PORT=80 NGINX_ENTRYPOINT_LOCAL_RESOLVERS=1 TRUSTED_PROXY=127.0.0.1
COPY nginx/default.conf.template /etc/nginx/templates/
COPY --chmod=755 nginx/10-backend-url.envsh /docker-entrypoint.d/
COPY --from=build /app/dist /usr/share/nginx/html
