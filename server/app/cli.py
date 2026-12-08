"""Server commands. `python -m app.cli create-owner --email you@example.com --organization Hive` makes the first Owner."""

import argparse
import getpass
import re
import sys

from sqlalchemy.orm import Session

from app.db import engine
from app.services import auth

EMAIL = re.compile(r"^[^@\s]+@[^@\s]+\.[^@\s]+$")


def _read_password() -> str:
    """Ask for the password without echoing it, or read one line when stdin is not a terminal.

    Returns:
        The password as typed.
    """
    if sys.stdin.isatty():
        return getpass.getpass("Password: ")
    return sys.stdin.readline().rstrip("\n")


def create_owner(email: str, organization: str) -> int:
    """Create an organization and its Owner, reading the password from the terminal.

    Args:
        email: Login email of the Owner.
        organization: Name of the organization.

    Returns:
        The exit code: 0 on success, 1 on bad input or a taken email.
    """
    email = email.strip().lower()
    if not EMAIL.match(email) or len(email) > 254:
        print("That is not an email address.", file=sys.stderr)
        return 1
    if not 1 <= len(organization.strip()) <= 100:
        print("The organization name must be 1 to 100 characters.", file=sys.stderr)
        return 1
    password = _read_password()
    if not 8 <= len(password) <= 128:
        print("The password must be 8 to 128 characters.", file=sys.stderr)
        return 1
    with Session(engine) as session:
        try:
            auth.register(session, email, password, organization.strip())
        except auth.EmailTaken:
            print(f"{email} is already registered.", file=sys.stderr)
            return 1
    print(f"Owner {email} of {organization.strip()} created.")
    return 0


def main(argv: list[str] | None = None) -> int:
    """Run a server command.

    Args:
        argv: Command line arguments, defaults to sys.argv.

    Returns:
        The exit code.
    """
    parser = argparse.ArgumentParser(prog="python -m app.cli")
    commands = parser.add_subparsers(dest="command", required=True)
    owner = commands.add_parser("create-owner", help="Create an organization and its Owner.")
    owner.add_argument("--email", required=True)
    owner.add_argument("--organization", required=True)
    args = parser.parse_args(argv)
    return create_owner(args.email, args.organization)


if __name__ == "__main__":
    sys.exit(main())
