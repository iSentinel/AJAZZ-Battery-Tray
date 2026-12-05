"""Bound UTF-8 document serialization without changing the emitter format."""

from typing import TextIO


class BoundedText:
    """Count encoded bytes, including the destination newline policy."""

    encoding = 'utf-8'

    def __init__(self, stream: TextIO, limit: int, newline: str = '\n') -> None:
        """Wrap a text sink with a strictly positive byte budget."""
        if type(limit) is not int or limit <= 0 or newline not in ('\n', '\r\n'):
            raise ValueError('Invalid document budget')
        self.stream = stream
        self.limit = limit
        self.newline = newline
        self.size = 0

    def write(self, text: str) -> int:
        """Refuse each write before emitting bytes beyond the budget."""
        remaining = self.limit - self.size
        if len(text) > remaining:
            raise ValueError('Document exceeds byte budget')
        size = len(text.replace('\n', self.newline).encode(self.encoding))
        if size > remaining:
            raise ValueError('Document exceeds byte budget')
        count = self.stream.write(text)
        if count != len(text):
            raise OSError('Incomplete document write')
        self.size += size
        return count
