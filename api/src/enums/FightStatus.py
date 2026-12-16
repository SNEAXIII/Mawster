from enum import Enum


class FightStatus(str, Enum):
    PENDING = "pending"
    COMPLETED = "completed"
    NOT_DONE = "not_done"
