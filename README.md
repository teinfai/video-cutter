# Video Cutter

Video Cutter saves a YouTube video as MP4 parts or the whole sound as one MP3. You can preview each finished file in the app.

## Download and first open

Download the file for your computer from [Releases](https://github.com/teinfai/video-cutter/releases).

- **Mac (Apple silicon or Intel)**. Download the `.dmg`, open it, drag **Video Cutter** to **Applications**, then open it there. If macOS blocks the app, open **System Settings → Privacy & Security → Open Anyway**.
- **Windows x64**. Download and run the `-setup.exe` installer, then open **Video Cutter**. If SmartScreen appears, choose **More info → Run anyway**.

The first time you open it, it needs an internet connection to download and check the video tools. Start becomes available when they are ready.

New versions download automatically and take effect the next time you open the app. You can also select **Check for updates**. If you use version 1.x, install the desktop app once to switch to the new updater.

## How to use

1. Paste one or more YouTube links, or type a link and press **Enter**.
2. Choose **MP4** for video parts or **MP3** for the full sound at 192 kbps. The app starts with MP4 each time.
3. For MP4, choose **Cut for**. For Flova upload, choose **Best quality** or **Fast**. For a reference, choose the whole video or one clip and its start time. A timestamp in a pasted reference link fills in the start time.
4. Use **Change** to pick a different save folder. Press **Start** to download.
5. Select a finished file to play it. Use **Open folder** to see the output or **Copy path** to copy its location. **Stop** keeps your finished files.

## Targets

| Cut for | Output |
| --- | --- |
| Flova upload | Parts up to 8 minutes |
| Kling 3.0 Omni reference | Up to 8 seconds |
| Gemini Omni Flash reference | Up to 10 seconds |
| Wan 3.0 reference | Up to 15 seconds |
| MiniMax H3 reference | Up to 15 seconds |
| Seedance 2.0 reference | Up to 16 seconds |
| Seedance 2.5 reference | Up to 30 seconds |
| Kling 4.0 reference | Up to 30 seconds |

## Quality

- **Best quality** — Sharpest picture. Makes a new 1080p video, so it takes longer.
- **Fast** — Quick. Uses YouTube's own 1080p file, so the picture is softer.

If a Fast part runs longer than eight minutes, run it again with Best quality. Reference clips always use the precise cut.

## Where files go

By default, each video gets a folder named after its title inside **Downloads**. Cutting the same video again creates a numbered folder. The result shows the full path. The app remembers your target, upload quality, and save folder.

## Troubleshooting

- **YouTube blocked the download.** If a VPN is on, turn it off and try again.
- **Could not get the video tools.** Check your internet connection and reopen Video Cutter.
- **Not enough free space.** Free the space shown in the message. The download and the finished parts both need room.
- **Something went wrong.** The last run’s log is at `~/Library/Application Support/VideoCutter/log.txt` on Mac or `%AppData%\VideoCutter\log.txt` on Windows.

## Quit

Close the window to quit. During a cut, choose **Yes** to stop and quit, or **No** to keep cutting. Opening the app again brings the existing window to the front.
