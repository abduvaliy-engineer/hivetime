"""Add screenshot file name

Revision ID: c3f1a7d2e960
Revises: b985d24508cc
Create Date: 2026-12-25 22:50:00.000000

"""
from typing import Sequence, Union

from alembic import op
import sqlalchemy as sa


# revision identifiers, used by Alembic.
revision: str = 'c3f1a7d2e960'
down_revision: Union[str, Sequence[str], None] = 'b985d24508cc'
branch_labels: Union[str, Sequence[str], None] = None
depends_on: Union[str, Sequence[str], None] = None


def upgrade() -> None:
    """Upgrade schema."""
    with op.batch_alter_table('screenshots', schema=None) as batch_op:
        batch_op.add_column(sa.Column('file_name', sa.String(), nullable=True))


def downgrade() -> None:
    """Downgrade schema."""
    with op.batch_alter_table('screenshots', schema=None) as batch_op:
        batch_op.drop_column('file_name')
