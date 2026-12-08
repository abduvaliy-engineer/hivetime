"""Health endpoint."""

from fastapi import APIRouter, Depends, Response
from sqlalchemy.orm import Session

from app.db import get_session
from app.services.health import check_health

router = APIRouter()


# The form feed ends the OpenAPI description so Args and Returns stay out of the API docs.
@router.get("/health", responses={503: {"description": "A service is down."}})
def health(response: Response, session: Session = Depends(get_session)) -> dict[str, str]:
    """Report the status of each service: "ok" or "error".

    \f
    Args:
        response: Outgoing response, set to 503 when a service is down.
        session: Database session for the check.

    Returns:
        One key per service, each "ok" or "error".
    """
    statuses = check_health(session)
    if any(status != "ok" for status in statuses.values()):
        response.status_code = 503
    return statuses
