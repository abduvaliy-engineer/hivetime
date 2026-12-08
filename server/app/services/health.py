"""Health checks for the services the server depends on."""

import logging

from sqlalchemy import text
from sqlalchemy.exc import SQLAlchemyError
from sqlalchemy.orm import Session

logger = logging.getLogger(__name__)


def check_health(session: Session) -> dict[str, str]:
    """Check each service and report its status.

    Args:
        session: Database session used to probe the database.

    Returns:
        One key per service, each "ok" or "error".
    """
    try:
        session.execute(text("SELECT 1"))
    except SQLAlchemyError:
        logger.exception("Database health check failed")
        return {"db": "error"}
    return {"db": "ok"}
