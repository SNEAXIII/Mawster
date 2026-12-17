from enum import Enum


class FeedbackStatus(str, Enum):
    SENT = "sent"
    READ = "read"
    HANDLED = "handled"
