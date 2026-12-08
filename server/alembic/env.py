"""Alembic environment: runs migrations against the server database."""

from alembic import context

# Imported so Base.metadata knows every table.
from app import models  # noqa: F401
from app.db import Base, engine

# shortcut: online mode only, add offline SQL output if migration scripts are ever needed.
with engine.connect() as connection:
    # Batch mode because SQLite cannot ALTER most columns in place.
    context.configure(connection=connection, target_metadata=Base.metadata, render_as_batch=True)
    with context.begin_transaction():
        context.run_migrations()
