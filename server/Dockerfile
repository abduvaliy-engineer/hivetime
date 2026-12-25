# The web Dashboard is built here and served by FastAPI from /web/dist.
FROM node:24-slim AS web
WORKDIR /web
COPY --from=webapp package.json package-lock.json ./
RUN npm ci
COPY --from=webapp . .
RUN npm run build

FROM python:3.14-slim
COPY --from=ghcr.io/astral-sh/uv:0.13 /uv /bin/uv

RUN useradd --create-home hivetime && mkdir /data && chown hivetime /data
WORKDIR /app

COPY pyproject.toml uv.lock ./
RUN uv sync --frozen --no-dev
COPY . .
COPY --from=web /web/dist /web/dist

USER hivetime
ENV PATH="/app/.venv/bin:$PATH" WEB_DIST=/web/dist SCREENSHOTS_DIR=/data/screenshots
EXPOSE 8300
CMD ["sh", "-c", "alembic upgrade head && exec uvicorn app.main:app --host 0.0.0.0 --port 8300"]
