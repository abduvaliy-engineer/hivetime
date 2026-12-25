"""Screenshots: sync uploads them, their user and an Owner list, view and delete them (Q102 to Q106)."""

import uuid
from collections.abc import Sequence
from datetime import datetime, timedelta
from typing import Annotated, Any

from fastapi import APIRouter, Depends, File, Form, HTTPException, Query, Response, UploadFile
from fastapi.responses import FileResponse
from pydantic import AwareDatetime, BaseModel, ConfigDict
from sqlalchemy.orm import Session

from app.db import get_session
from app.dependencies import current_user
from app.models import Screenshot, User
from app.routers.time_entries import Reason
from app.services import screenshots

router = APIRouter(prefix="/api/screenshots", tags=["screenshots"])

NO_SHOT: dict[int | str, dict[str, Any]] = {404: {"description": "You can see no such screenshot."}}
# Same limit as the other lists (Q57), so one request never reads months of rows.
MAX_RANGE = timedelta(days=31)


class ScreenshotOut(BaseModel):
    """A screenshot as the API shows it, time in UTC. The image itself is at `/api/screenshots/{id}/image`."""

    model_config = ConfigDict(from_attributes=True)

    id: int
    client_id: uuid.UUID
    user_id: int
    entry_id: int
    taken_at: datetime


def read_jpeg(image: UploadFile) -> bytes:
    """Read an uploaded image and check it is a JPEG of at most 2 MB.

    Args:
        image: The uploaded file.

    Returns:
        Its bytes.

    Raises:
        HTTPException: 413 if it is too big, 415 if it is not a JPEG.
    """
    data = image.file.read(screenshots.MAX_BYTES + 1)
    if len(data) > screenshots.MAX_BYTES:
        raise HTTPException(413, "A screenshot may be at most 2 MB")
    if image.content_type != "image/jpeg" or not data.startswith(b"\xff\xd8\xff"):
        raise HTTPException(415, "A screenshot must be a JPEG")
    return data


# The form feed ends the OpenAPI description so Args, Returns and Raises stay out of the API docs.
@router.post(
    "",
    status_code=201,
    response_model=ScreenshotOut,
    responses={
        200: {"description": "This client id was uploaded before. The stored screenshot is returned unchanged."},
        413: {"description": "The image is bigger than 2 MB."},
        415: {"description": "The image is not a JPEG."},
        422: {"description": "You have no time entry with that client id, or it does not contain `taken_at`."},
    },
)
def upload_screenshot(
    response: Response,
    client_id: Annotated[uuid.UUID, Form()],
    entry_client_id: Annotated[uuid.UUID, Form()],
    taken_at: Annotated[AwareDatetime, Form()],
    image: Annotated[UploadFile, File()],
    user: User = Depends(current_user),
    session: Session = Depends(get_session),
) -> Screenshot:
    """Upload a screenshot from sync, after its time entry. Sending the same `client_id` again never duplicates it.

    \f
    Args:
        response: Used to answer 200 instead of 201 for a repeated upload.
        client_id: Id the desktop app gave the screenshot.
        entry_client_id: Client id of the time entry it was taken in.
        taken_at: When it was taken; must lie inside the entry.
        image: The JPEG, at most 2 MB.
        user: The logged-in user who took it.
        session: Database session.

    Returns:
        The stored screenshot.

    Raises:
        HTTPException: 413 or 415 for a bad image, 422 for an unknown entry or one that does not contain taken_at.
    """
    jpeg = read_jpeg(image)
    try:
        shot, created = screenshots.upload(session, user, client_id, entry_client_id, taken_at, jpeg)
    except screenshots.ScreenshotNotFound:
        # 422, not 404: a server without this route answers 404, and the app keeps its screenshots for that one.
        raise HTTPException(422, "Time entry not found") from None
    except screenshots.NotInEntry:
        raise HTTPException(422, "A screenshot must be taken inside its time entry") from None
    if not created:
        response.status_code = 200
    return shot


@router.get("", response_model=list[ScreenshotOut])
def list_screenshots(
    start: AwareDatetime,
    stop: AwareDatetime,
    user: User = Depends(current_user),
    session: Session = Depends(get_session),
) -> Sequence[Screenshot]:
    """List screenshots taken from `start` until `stop` (at most 31 days), oldest first.

    An Owner sees everyone's in the organization, a Member their own.

    \f
    Args:
        start: First moment of the range.
        stop: Moment the range ends.
        user: The logged-in Owner or Member.
        session: Database session.

    Returns:
        The screenshots, oldest first.

    Raises:
        HTTPException: 422 if the range is empty or longer than 31 days.
    """
    if not timedelta(0) < stop - start <= MAX_RANGE:
        raise HTTPException(422, "The range must end after it starts and span at most 31 days")
    return screenshots.list_screenshots(session, user, start, stop)


@router.get("/{shot_id}/image", response_class=FileResponse, responses=NO_SHOT)
def screenshot_image(
    shot_id: int, user: User = Depends(current_user), session: Session = Depends(get_session)
) -> FileResponse:
    """Get the JPEG of a screenshot you can see.

    \f
    Args:
        shot_id: Id of the screenshot.
        user: The logged-in Owner or Member.
        session: Database session.

    Returns:
        The image.

    Raises:
        HTTPException: 404 if the user can see no such screenshot or its file is gone.
    """
    try:
        file = screenshots.path(screenshots.find(session, user, shot_id))
    except screenshots.ScreenshotNotFound:
        raise HTTPException(404, "Screenshot not found") from None
    if not file.is_file():
        raise HTTPException(404, "Screenshot not found")
    return FileResponse(file, media_type="image/jpeg")


@router.delete("/{shot_id}", status_code=204, responses=NO_SHOT)
def delete_screenshot(
    shot_id: int,
    reason: Annotated[Reason, Query()],
    user: User = Depends(current_user),
    session: Session = Depends(get_session),
) -> None:
    """Delete a screenshot you can see. Its 10-minute block stops counting: the time entry is cut around it.

    The `reason` is kept in the change history of the time entry. An entry that was already trimmed so that the block
    lies outside it does not change, and then nothing is added to its history.

    \f
    Args:
        shot_id: Id of the screenshot.
        reason: Why the screenshot and its time go.
        user: The logged-in Owner or Member.
        session: Database session.

    Raises:
        HTTPException: 404 if the user can see no such screenshot.
    """
    try:
        screenshots.delete_screenshot(session, user, shot_id, reason)
    except screenshots.ScreenshotNotFound:
        raise HTTPException(404, "Screenshot not found") from None
