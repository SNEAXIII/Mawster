from enum import Enum


class FeedbackArea(str, Enum):
    VISION_IMPORT = "vision_import"
    ROSTER = "roster"
    ALLIANCE = "alliance"
    WAR = "war"
    DEFENSE = "defense"
    TOOLS = "tools"
    OTHER = "other"
