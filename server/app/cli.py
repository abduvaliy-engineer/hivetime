"""Server commands for whoever administers the server: create-owner, set-password and restore-member."""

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


def _read_new_password() -> str | None:
    """Ask for a new password and check its length.

    Returns:
        The password, or None after printing why it was refused.
    """
    password = _read_password()
    if not 8 <= len(password) <= 128:
        print("The password must be 8 to 128 characters.", file=sys.stderr)
        return None
    return password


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
    password = _read_new_password()
    if password is None:
        return 1
    with Session(engine) as session:
        try:
            auth.register(session, email, password, organization.strip())
        except auth.EmailTaken:
            print(f"{email} is already registered.", file=sys.stderr)
            return 1
    print(f"Owner {email} of {organization.strip()} created.")
    return 0


def set_password(email: str) -> int:
    """Replace a person's password, read from the terminal, and end their logins (Q175).

    Args:
        email: Login email of the person.

    Returns:
        The exit code: 0 on success, 1 on a refused password or an unknown email.
    """
    email = email.strip().lower()
    password = _read_new_password()
    if password is None:
        return 1
    with Session(engine) as session:
        try:
            user = auth.set_password(session, email, password)
        except auth.UserNotFound:
            print(f"No one is registered with {email}.", file=sys.stderr)
            return 1
        removed = user.removed
    print(f"Password of {email} changed. Their old logins have ended.")
    if removed:
        print(f"{email} is removed and still cannot log in; restore-member lets them back in.")
    return 0


def restore_member(email: str) -> int:
    """Undo the removal of a person, keeping their past hours (Q175).

    Args:
        email: Login email of the person.

    Returns:
        The exit code: 0 on success, 1 on an unknown email or someone who is not removed.
    """
    email = email.strip().lower()
    with Session(engine) as session:
        try:
            auth.restore_member(session, email)
        except auth.UserNotFound:
            print(f"No one is registered with {email}.", file=sys.stderr)
            return 1
        except auth.NotRemoved:
            print(f"{email} is not removed.", file=sys.stderr)
            return 1
    print(f"{email} is restored and can log in with the password they last had. If they forgot it, run set-password.")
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
    password = commands.add_parser("set-password", help="Give a person a new password and end their logins.")
    password.add_argument("--email", required=True)
    restore = commands.add_parser("restore-member", help="Undo the removal of a person, keeping their hours.")
    restore.add_argument("--email", required=True)
    args = parser.parse_args(argv)
    if args.command == "create-owner":
        return create_owner(args.email, args.organization)
    if args.command == "set-password":
        return set_password(args.email)
    return restore_member(args.email)


if __name__ == "__main__":
    sys.exit(main())
