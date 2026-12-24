from enum import Enum


class FeedbackTopic(str, Enum):
    BUG = "bug"
    IMPROVEMENT = "improvement"
    CONFUSED = "confused"
    OTHER = "other"
    # Set by a Feedback Prompt, never offered in the topic dropdown.
    SEASON_END = "season_end"
    ONBOARDING = "onboarding"
