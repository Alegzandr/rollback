// Every text of the site in English. fr.mjs has the same keys: the build fails when one is missing.

export default {
  lang: 'en',
  name: 'English',
  language: { title: 'Language', close: 'Close' },
  title: 'Rollback, clips of your games in one key',
  description:
    'Rollback keeps the last 5 minutes of your screen in memory. Press F8 and they become a clip. Free and open source, for Windows 10 and 11.',
  skip: 'Skip to content',
  nav: { docs: 'Documentation', source: 'Source code', download: 'Download', home: 'Rollback, home' },

  hero: {
    title: ['Did you see that?', 'Rollback did.'],
    text: 'It keeps the last 5 minutes of your game in memory. Press F8 and they become a clip.',
    button: 'Download for Windows',
    small: 'Windows 10 and 11, free and open source',
    video: 'Rollback at work: a game is played, F8 is pressed, the clip lands in the gallery, then only the good moment is kept.',
    pause: 'Pause',
    play: 'Play',
  },

  mix: [
    {
      title: 'The reflex of ShadowPlay',
      text: 'Nothing to start, nothing to plan. You play, and when it was worth it, you press. Whether your card is an NVIDIA, an AMD or an Intel.',
    },
    {
      title: 'The engine of OBS Studio',
      text: 'Rollback captures and encodes with the library of OBS. No scene to create, no source to add, no bitrate to work out.',
    },
    {
      title: 'And what you were missing',
      text: 'A gallery sorted by time, a lossless cut in a second and a cleanup that never touches your favorites.',
    },
  ],

  adjust: {
    title: 'Five minutes is too long.|Keep the right moment.',
    text: 'The key press is on the right, the action just before it. Drag the start, drag the end, and that’s your clip.',
    image: 'The editor of Rollback: the video, and below it a timeline with the last 30 seconds selected',
    points: [
      ['The last 30 seconds are ready', '15 seconds, 1 minute or the whole clip are one click away.'],
      ['No loss of quality', 'The video is cut, never encoded again. You keep the picture of your game, without waiting for an export.'],
      ['Discord, TikTok, YouTube, X', 'One click makes a file ready to post, with your voice in it. To go further, another one opens your clip in SelfCut, a free editor in your browser.'],
    ],
  },

  gallery: {
    title: '“It was yesterday, around\u00a09.”|That’s enough to find it.',
    text: 'Every clip sits at its time, one row per day. Move the mouse over it to go through it, click to open it right there.',
    image: 'The gallery of Rollback: today’s clips in large, then one row per day with every clip at its time',
  },

  choices: {
    title: 'Nothing to set up.|The right choices are made.',
    text: 'Install it and play. If a choice does not suit you, everything fits on one screen.',
    rows: [
      ['Picture', '1080p at 60 frames per second', 'Sharp and smooth, without filling your disk. Go up to the resolution of your screen and 120 frames per second if you like.'],
      ['Format', 'The best your graphics card can do', 'AV1, or HEVC, or H.264. Rollback tries them and keeps the first one that really works.'],
      ['Sound', 'The PC and your mic, apart', 'On two tracks. It follows your headset when you switch, and its own sound is never in the clip.'],
      ['Space', 'A tenth of your disk', 'Past that, the oldest clips go to the recycle bin. A favorite never leaves.'],
    ],
  },

  quiet: {
    title: 'While you play,|you forget it’s there.',
    points: [
      ['Nothing on screen', 'No overlay, no notification. Just a sound once your clip is saved.'],
      ['Nothing on your disk', 'Everything stays in memory until you press the key.'],
      ['No window left running', 'Close the interface and all its processes end. Only the engine and its icon remain.'],
      ['No update in the middle of a match', 'Rollback never restarts while a game fills the screen.'],
    ],
  },

  safe: {
    title: 'Your clips are yours,|and no one else’s.',
    points: [
      ['They stay on your PC', 'No account, no upload, no analytics. Rollback only goes online for its updates.'],
      ['It deletes nothing for good', 'What leaves goes to the Windows recycle bin, where you can get it back.'],
      ['Everything can be checked', 'The code is public, and Rollback installs without administrator rights.'],
      ['It stays out of the game when it can', 'It films the screen, from the outside. There is one exception, true exclusive fullscreen.'],
    ],
    link: 'What to know about anti-cheats',
  },

  get: {
    title: 'Install it before|your next game.',
    button: 'Download Rollback',
    small: 'Windows 10 or 11, 64-bit',
    or: 'Or in PowerShell',
    copy: 'Copy',
    copied: 'Copied',
    warning: 'Rollback is not signed, so Windows may show a warning.',
    link: 'What to do then',
  },

  footer: {
    credits: 'Game footage, trimmed and cropped: Overwatch 2 by <a href="https://archive.org/details/2026-12-02_-_Overwatch">Feureau</a> (<a href="https://www.gnu.org/licenses/gpl-3.0.html">GPL 3.0</a>) and Dota 2 by <a href="https://archive.org/details/viper-grandmaster">gharren</a> (<a href="https://creativecommons.org/licenses/by-nc-sa/4.0/">CC BY-NC-SA 4.0</a>).',
    legal:
      'Rollback is an independent project under the GPL 3 license. It is neither made nor endorsed by NVIDIA or the OBS project. NVIDIA and ShadowPlay are trademarks of NVIDIA Corporation. Overwatch is a trademark of Blizzard Entertainment and Dota a trademark of Valve, neither of which is connected to Rollback.',
  },

  docs: {
    title: 'Rollback documentation',
    heading: 'Documentation',
    description: 'Install Rollback, save and adjust a clip, change the settings, understand anti-cheats and fix a problem.',
    intro: 'Play, press F8, keep the right moment. The rest is here if you need it.',
    contents: 'Contents',
    sections: [
      ['install', 'Install', `
<p>You need Windows 10 (version 2004 or later) or Windows 11, 64-bit. <a href="{download}">Download the installer</a> and open it, or paste this command in PowerShell:</p>
{command}
<p>Rollback starts right away and adds its icon next to the clock. From then on it starts with Windows, without opening a window.</p>
<h3 id="warning">If Windows shows a warning</h3>
<p>Rollback has no signing certificate, as these cost money. So Windows does not know it.</p>
<ul>
<li>SmartScreen says that Windows protected your PC: click “More info”, then “Run anyway”.</li>
<li>If Smart App Control is on, it blocks Rollback, and allows no exception.</li>
</ul>
<p>To check that your file comes from the repository, compare its hash with <code>SHA256SUMS</code>, published next to every version.</p>`],
      ['save', 'Save a clip', `
<p>Press <kbd>F8</kbd> while you play. The last 5 minutes are written to <code>Videos\\Rollback</code>, and you hear a sound:</p>
<ul>
<li>two notes going up: your clip is saved,</li>
<li>two notes going down: it is not. Open Rollback, the gallery tells you why.</li>
</ul>
<p>Rollback films your main screen, desktop included. The PC sound and your microphone are on two separate tracks.</p>
<h3>The icon next to the clock</h3>
<p>Double-click it to open the gallery. A right click opens or closes Rollback, and updates it when a version is ready. Closing the window does not stop the recording. Closing from the icon does, and closes the window too.</p>
<p>The window closes by itself when a game comes to the front, to leave it the memory. If you were adjusting a clip, it comes back after the game.</p>`],
      ['adjust', 'Keep the right moment', `
{adjust}
<p>Open a clip: its last 30 seconds are already selected. Move the start and the end, then click “Keep this moment”. The moment takes the place of the recording, which goes to the recycle bin.</p>
<p>The video is not encoded again, so the start snaps to precise points, one per second, marked on the timeline. What you see is what you keep.</p>
<table>
<thead><tr><th>Key</th><th>Action</th></tr></thead>
<tbody>
<tr><td><kbd>Space</kbd></td><td>Play or pause</td></tr>
<tr><td><kbd>Left</kbd> <kbd>Right</kbd></td><td>Move by 0.1 s, or by 1 s with <kbd>Shift</kbd></td></tr>
<tr><td><kbd>I</kbd> <kbd>O</kbd></td><td>Put the start or the end here</td></tr>
<tr><td><kbd>Enter</kbd></td><td>Keep this moment</td></tr>
<tr><td><kbd>F</kbd></td><td>Add to favorites</td></tr>
<tr><td><kbd>Del</kbd></td><td>Delete the clip</td></tr>
<tr><td><kbd>Esc</kbd></td><td>Back to the gallery</td></tr>
</tbody></table>
<h3>For Discord, TikTok, YouTube and X</h3>
<p>Once the moment is kept, “Export for socials” makes a file ready to post: under 20 MB for Discord, vertical for TikTok, Reels and Shorts. The game and your microphone are mixed, so everyone hears both. The file goes in the <code>Exports</code> folder, next to your clips, and your clip does not change. Ask for the same export again and Rollback gives it back at once, without making a second file.</p>
<h3>To edit it</h3>
<p>“Edit in SelfCut” opens your clip in <a href="https://selfcut.alegzandr.com">SelfCut</a>, an editor that runs in your browser. The clip goes straight from Rollback to the page, without leaving your PC. Allow the access if your browser asks.</p>
<h3>If you play in 4:3</h3>
<p>A stretched 4:3 game is stretched in the clip too, as on your screen. If your desktop itself is narrower than 16:9, Rollback stretches the picture when it plays, and a button in the editor brings the original shape back.</p>`],
      ['gallery', 'Find a clip', `
{gallery}
<p>The Timeline puts every clip at its time, with one row per day. A day runs from 6 AM to 6 AM, so that your evenings are not cut in two. The List is handier to go far back.</p>
<ul>
<li>Move the mouse over a clip to go through it. A click opens it at that moment.</li>
<li>The arrow keys go from clip to clip.</li>
<li>The star makes a clip a favorite: the cleanup will never delete it.</li>
<li>“Open folder” shows the file in Explorer. It is a regular MP4, to send wherever you like.</li>
<li>A right click on a clip brings up everything you can do with it.</li>
</ul>
<h3 id="delete">Delete and select</h3>
<p>The bin under a clip or the <kbd>Del</kbd> key deletes it at once. You have about ten seconds to change your mind, with “Undo” or <kbd>Ctrl</kbd> <kbd>Z</kbd>, then it goes to the Windows recycle bin. Only favorites ask you first.</p>
<p>A clip deleted from the File Explorer leaves the gallery too.</p>
<p>To take care of several clips together, tick the box in the corner of each picture, or use <kbd>Ctrl</kbd> and <kbd>Shift</kbd> as in Windows. <kbd>Ctrl</kbd> <kbd>A</kbd> selects everything, <kbd>Esc</kbd> clears the selection.</p>`],
      ['settings', 'Change a setting', `
<table class="stack">
<thead><tr><th>Setting</th><th>At first</th><th>Good to know</th></tr></thead>
<tbody>
<tr><td>Shortcut</td><td>F8</td><td>A key or a combination. Windows keeps F12 for itself.</td></tr>
<tr><td>Clip length</td><td>5 minutes</td><td>From 2 to 20 minutes. The longer it is, the more memory it takes, up to a quarter of the PC’s.</td></tr>
<tr><td>Resolution</td><td>1080p</td><td>Up to that of your screen, never enlarged. An ultrawide screen keeps its shape.</td></tr>
<tr><td>Frame rate</td><td>60</td><td>30, 60 or 120, never above the refresh rate of your screen.</td></tr>
<tr><td>Sound and microphone</td><td>Default</td><td>The ones that Windows uses. If the device you chose is unplugged, the one of Windows takes over.</td></tr>
<tr><td>Sound on save</td><td>25%</td><td>You hear it while you set it. At 0%, Rollback stays silent, even when a clip could not be saved.</td></tr>
<tr><td>Clips folder</td><td>Videos\\Rollback</td><td>If you change it, Rollback offers to move your clips.</td></tr>
<tr><td>Maximum space</td><td>10% of the disk</td><td>Between 25 and 200 GB at first.</td></tr>
<tr><td>Start with Windows</td><td>On</td><td>No window, just the icon.</td></tr>
</tbody></table>
<p>Changing the length, the resolution or the frame rate empties the memory: wait a little before your next clip.</p>
<p>The video format and HDR have no setting. Rollback takes the best format your card can encode, and records in HDR when Windows shows it and your card allows it.</p>`],
      ['space', 'Manage the space', `
<p>When your clips go past the maximum space, Rollback moves the oldest ones to the recycle bin: first those you did not adjust, then the others. Never your favorites, and never during a game.</p>
<p>If your favorites fill nearly all the space, the cleanup stops and the gallery tells you. Your new clips are still saved.</p>
<p>Rollback always leaves 5 GB free on the disk. Below that, it stops saving. Remember to empty the recycle bin, as it counts as used space.</p>`],
      ['anti-cheat', 'Anti-cheats', `
<p>Rollback never reads or changes the memory of a game. In a window, in borderless and in most kinds of fullscreen, it films the screen from the outside and loads nothing into the game.</p>
<p><strong>There is one exception.</strong> A game in true exclusive fullscreen is invisible to screen captures. Rollback then loads the capture module of OBS Studio into it, signed by OBS and unchanged. It does not do so for the games known to refuse it, such as CS2, Destiny 2 or Roblox. <a href="/no-game-capture.txt">Their list</a> is on this site, and Rollback reads it when it starts, then every 6 hours.</p>
<p>No maker of an anti-cheat guarantees in writing that it accepts Rollback, and we do not promise it for them. To keep everything out of your game, play in borderless or in a window.</p>`],
      ['updates', 'Updates and uninstall', `
<p>Rollback looks for a new version when it starts, then every 6 hours. It installs it when it starts or once you stopped using the PC, never over a fullscreen program. You can also do it at once with a right click on the icon.</p>
<p>To uninstall it, go through the Installed apps of Windows. Your clips stay in their folder.</p>`],
      ['help', 'Fix a problem', `
<details><summary>F8 does nothing</summary><p>Another program may be using this key. The gallery tells you, and you can pick another one in the settings. Also check that the icon of Rollback is next to the clock.</p></details>
<details><summary>The clip shows my desktop instead of the game</summary><p>Some games sometimes hide from recordings, such as VALORANT. Restarting the game usually fixes it. Rollback never forces its way in.</p></details>
<details><summary>A Vulkan game gives an empty picture</summary><p>Exclusive fullscreen in Vulkan is not supported. Switch the game to borderless.</p></details>
<details><summary>The clip is shorter than expected</summary><p>The memory starts from zero when Rollback starts, when the screen changes resolution and when the PC wakes up. It also never goes over a quarter of the PC’s memory.</p></details>
<details><summary>My editing software does not open the clip</summary><p>Your clip is probably in AV1, which some programs do not read yet, Premiere among them. Convert it to H.264, with HandBrake for example.</p></details>
<details><summary>Do I lose frames per second?</summary><p>A few, as many as with OBS Studio with the same settings. On our test PC, that is about 3% fewer frames per second when the processor limits the game, and about 11% when the graphics card is already at its limit. Keeping 5 minutes also takes memory: 1.4 GB in our 30 minute test.</p><p>These figures come from a Ryzen 7 9850X3D and an RTX 4080 SUPER, with a test game and clips in 1080p at 60 frames per second. We have not measured real games yet, nor an AMD or Intel card. <a href="https://github.com/Alegzandr/rollback/blob/main/docs/performance.md">Every measure</a> is public. Without a compatible card, the processor encodes, and then you can feel it.</p></details>
<details><summary>Where are the logs?</summary><p>In <code>%LOCALAPPDATA%\\Rollback\\logs</code>. Attach <code>engine.log</code> and <code>obs.log</code> when you <a href="{issues}">report a problem</a>.</p></details>`],
    ],
  },
};
