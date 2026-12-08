"""Database engine and session for the server."""


def get_session():
    """Yield a database session for one request.

    Raises:
        NotImplementedError: Until the engine is wired up.
    """
    raise NotImplementedError
