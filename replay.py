import os
import pty
import time
import sys
import select
import termios
import tty
import struct
import fcntl

# --- CONFIG ---
LOG_FILE = "input.log"
SPEED = 0.05  # Delay between chunks

def get_terminal_size():
    s = struct.pack("HHHH", 0, 0, 0, 0)
    try:
        x = fcntl.ioctl(sys.stdout.fileno(), termios.TIOCGWINSZ, s)
        return x
    except:
        return struct.pack("HHHH", 24, 80, 0, 0)

def set_terminal_size(fd, size_packed):
    fcntl.ioctl(fd, termios.TIOCSWINSZ, size_packed)

def parse_chunks(data_bytes):
    """
    Groups raw bytes into logical chunks so escape sequences
    (CSI codes, Mouse codes) are sent atomically.
    """
    chunks = []
    i = 0
    n = len(data_bytes)

    while i < n:
        byte = data_bytes[i]

        # Check for Escape Character (0x1b)
        if byte == 0x1b:
            start = i
            i += 1
            if i >= n: # ESC at very end
                chunks.append(data_bytes[start:i])
                break
            
            # Check for CSI (Control Sequence Introducer) -> '['
            if data_bytes[i] == 0x5b: # '['
                i += 1
                # Scan forward for the "Final Byte" (0x40-0x7E)
                # Parameters (0-9, ;) are 0x30-0x3F
                # Intermediates are 0x20-0x2F
                while i < n:
                    curr = data_bytes[i]
                    i += 1
                    # If it's a valid final byte (letters, @, ~)
                    if 0x40 <= curr <= 0x7E:
                        break
                chunks.append(data_bytes[start:i])
            
            # Check for SS3 (Single Shift 3) -> 'O' (e.g. F1-F4 keys)
            elif data_bytes[i] == 0x4f: # 'O'
                i += 1
                if i < n: i += 1 # Consume the following char (e.g. 'P')
                chunks.append(data_bytes[start:i])
            
            # Alt+Key usually sends ESC + Key
            else:
                # Just include the next char with the ESC
                i += 1
                chunks.append(data_bytes[start:i])
        
        # UTF-8 Handling (Optional but recommended for robust TUIs)
        # If high bit is set (>= 128), it's a multi-byte char
        elif byte >= 0x80:
            start = i
            # Simple heuristic: consume until next byte is < 0x80 or start of new UTF sequence
            # Actually, proper UTF-8:
            # 110xxxxx -> 2 bytes
            # 1110xxxx -> 3 bytes
            # 11110xxx -> 4 bytes
            if (byte & 0xE0) == 0xC0: count = 2
            elif (byte & 0xF0) == 0xE0: count = 3
            elif (byte & 0xF8) == 0xF0: count = 4
            else: count = 1
            
            i += count
            if i > n: i = n
            chunks.append(data_bytes[start:i])

        else:
            # Standard ASCII char
            chunks.append(bytes([byte]))
            i += 1
            
    return chunks

def run():
    # 1. Read Data
    with open(LOG_FILE, 'rb') as f:
        raw_lines = f.readlines()
    
    # Clean script header/footer
    if len(raw_lines) >= 2:
        if b"Script started" in raw_lines[0]: raw_lines = raw_lines[1:]
        if b"Script done" in raw_lines[-1]: raw_lines = raw_lines[:-1]
    
    # Flatten to bytes
    full_data = b''.join(raw_lines)
    
    # 2. Parse into atomic chunks
    playback_chunks = parse_chunks(full_data)
    playback_idx = 0
    total_chunks = len(playback_chunks)

    old_tty_attrs = termios.tcgetattr(sys.stdin)

    # 3. Start PTY
    pid, master_fd = pty.fork()

    if pid == 0:
        os.execvp("cargo", ["cargo", "run"])
    else:
        try:
            tty.setraw(sys.stdin.fileno())
            set_terminal_size(master_fd, get_terminal_size())

            last_time = time.time()

            while True:
                # Watch for I/O
                r, _, _ = select.select([0, master_fd], [], [], 0.01)

                # Output from TUI -> Screen
                if master_fd in r:
                    data = os.read(master_fd, 10240)
                    if not data: break
                    os.write(sys.stdout.fileno(), data)

                # Playback Logic
                now = time.time()
                if playback_idx < total_chunks:
                    if now - last_time > SPEED:
                        # Write the WHOLE chunk at once
                        os.write(master_fd, playback_chunks[playback_idx])
                        playback_idx += 1
                        last_time = now
                
                # User takeover (only after playback ends)
                if playback_idx >= total_chunks and 0 in r:
                    d = os.read(0, 1024)
                    if not d: break
                    os.write(master_fd, d)

        except OSError:
            pass
        finally:
            termios.tcsetattr(sys.stdin, termios.TCSADRAIN, old_tty_attrs)
            print("\nReplay finished.")

if __name__ == "__main__":
    run()