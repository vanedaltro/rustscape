"""The exception of the package."""

from __future__ import annotations

from typing import TYPE_CHECKING, Any

if TYPE_CHECKING:
    from ._data import Message


class Error(Exception):
    """A problem in a model or during a run.

    Its text has all messages with their source lines. Programs should look at
    `code`, because the texts can change.

    If a function of the program raised an exception, that exception with its
    traceback is `original` and `__cause__`.

    Attributes:
        code: The kind of problem, such as `unit-mismatch`.
        message: What is wrong, in one sentence.
        file: Where the first problem is, if that is known.
        line: Its line, counted from 1.
        column: Its column in characters, counted from 1.
        help: Advice, if there is any.
        time: The time in seconds, for errors in a run.
        original: The exception of a function of the program.
        messages: All messages, each a `Message`.
    """

    def __init__(
        self,
        text: str,
        *,
        code: str = "general",
        message: str | None = None,
        file: str | None = None,
        line: int | None = None,
        column: int | None = None,
        help: str | None = None,
        time: float | None = None,
        original: BaseException | None = None,
        messages: tuple[Message, ...] = (),
    ) -> None:
        super().__init__(text)
        self.code = code
        self.message = text if message is None else message
        self.file = file
        self.line = line
        self.column = column
        self.help = help
        self.time = time
        self.original = original
        self.messages = messages

    def __repr__(self) -> str:
        return f"<rustscape.Error {self.code}: {self.message}>"

    def __reduce__(self) -> tuple[Any, ...]:
        # Exceptions restore only their arguments by themselves. This lets a
        # process pool hand an error to its caller.
        return (_restore, (type(self), str(self), dict(self.__dict__)))


# The place where users find it, for tracebacks.
Error.__module__ = "rustscape"


def _restore(kind: type[Error], text: str, fields: dict[str, Any]) -> Error:
    error = kind(text)
    error.__dict__.update(fields)
    error.__cause__ = error.original
    return error
