FROM python:3.14-slim
COPY --from=ghcr.io/astral-sh/uv:0.13 /uv /bin/uv

RUN useradd --create-home hivetime && mkdir /data && chown hivetime /data
WORKDIR /app

COPY pyproject.toml uv.lock ./
RUN uv sync --frozen --no-dev
COPY . .

USER hivetime
ENV PATH="/app/.venv/bin:$PATH"
EXPOSE 8300
CMD ["sh", "-c", "alembic upgrade head && exec uvicorn app.main:app --host 0.0.0.0 --port 8300 --workers 4"]
