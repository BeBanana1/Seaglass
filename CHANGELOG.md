# Changelog

One entry per `VERSION`, written by `pnpm release:prepare` from the notes of the pull
requests ([`changes/`](changes/README.md)). A **published** version carries a `v<version>` tag:
it is a release (installer and APK online), which also includes the intermediate
versions. Versions from before 2026-11-10 come from the old "Status" line
of `CLAUDE.md`; those that were not there reuse the subject of the commits that set their number.
The log was written in French until 0.5.96 and translated to English in 0.5.97.
Up to 0.5.106, an issue number `#n` is one of the former Gitea tracker; from 0.5.107 on,
one of GitHub.

This log is also shown in the app (Settings › About, gitea#340). An entry specific to
a platform starts with `Android:`, `Windows:`, `Linux:`, `macOS:` or `Desktop:` (Windows,
Linux and macOS) and is only shown there; without a prefix, it applies to all. `chore:` entries are not
shown. A published version's title ends with `(published <YYYY-MM-DD>)`; up to 0.5.238, the
versions without it are intermediate ones, included in the next published version.

## 0.10.0 (published 2027-01-02)

- Settings › Themes › Customize has a choice for the shape of the cover in "Now playing", for each theme: the theme's own, square, round, or vinyl (#571).
- Settings › Themes › Customize adds three styles for the play button, the progress bar and the volume: wave, console fader, and dots (#572).
- Settings › Themes: "Reset this theme" brings back the defaults of the theme in use: controls, icons and background of "Now playing", and on desktop the signal path, the next track and the cover. The other themes and the accent color do not change (#569).
- Android: add optional bit-perfect USB DAC output on Android 14+ using `AudioMixerAttributes` (toggled in Settings › Playback; ReplayGain is suspended only while a compatible USB DAC is active) (#549).
- Android: extend Android Auto with Mixes and Recent tabs, browsable albums/artists/playlists, and search / voice playback (`onSearch`) (#549).
- The icon of the play button stays readable whatever the accent color, chosen or taken from the cover, in Midnight, Showing and Seaglass (#565).
- Dark Studio: "Now playing" stays readable over a white or very light cover (#563).
- Settings › Themes › Customize has a choice for the background of "Now playing", for each theme: the theme's own, the blurred cover, or a plain color (#530).
- Settings › Display has a "Comfort" section: small, normal or large lyrics in "Now playing" (#529).
- Desktop: compact rows for the track lists, about 60 % more tracks on the screen, and the suggestions, sleep timer and mini player buttons can be taken out of the player bar (Settings › Display, "Comfort"). A running sleep timer always shows (#529).
- The accent color of any theme can follow the cover of the current track: choose "Cover" in Settings › Themes. It is made lighter or darker when it would be hard to see, and a black, white or gray cover keeps the theme's own color (#528).
- macOS: with "System default" as the audio output, the signal path shows the name of the device in use and follows it when you choose another one in macOS. Pausing when a device is unplugged and separate settings for each device now work there too (#547).
- macOS: music also plays when the system's temporary folder has a very long path (#547).
- chore: the largest Rust modules are split by responsibility (command list, themes, stream resolution, equalizer, playlist ETags, Pushkin messages, "Save for later" list), without a change of behavior (#546).
- chore: Android: the update check and the APK download share one HTTP client (#546).
- The app starts with less code to read: Settings, the recap, the blind test, the import of playlists and driving mode are loaded just after (#544).
- Backdrops and the bars of the current track stop moving while the window is minimized or covered, even during playback: less graphics work for what nobody sees (#544).
- Settings, with the keyboard: Tab goes from one group of choices to the next, the arrows move inside a group, and Space or Enter chooses (#545).
- chore: switches and groups of choices of Settings share their components, and the pages of an album, a playlist or an artist share the way they ignore late answers (#545).
- chore: Linux: `field-offset` 0.3.8 (the version in use was withdrawn by its author); the credential backend of Windows is only asked for on Windows; the Gradle archive is checked against its SHA-256, and the Android plugin is compiled against Android 17 like the app (#541).
- macOS: the system can say why Seaglass asks for the local network (Jam, remote control, playback on your other devices), and the cover in Control Center is safe to draw from several places at once (#536).
- Android: closing the TIDAL sign-in page can no longer crash on older versions of WebView, an update that Android never answers gives up after 2 minutes instead of staying on "installing", the widget scales its cover without holding up the interface, and Android Auto no longer shows a list from before a change (#537).
- Linux: shuffle, repeat and volume no longer flicker in the media controls of the desktop when they are changed there (#538).
- Windows: the buttons under the taskbar thumbnail stay sharp when the window moves to a screen with another scale (#538).
- Desktop: a global shortcut given to another action no longer runs the former one while it changes, and the list of Discord accounts stops at 32 (#538).
- Linux: the Discord presence also reaches the Flatpak versions of Discord Canary and Vesktop (#548).
- After signing in with another account, the home, library and playlists kept from the former one can no longer show up, even if the app was closed in the middle of the sign-in (#533).
- A stream that cannot be checked for encryption is refused with a clear error instead of being played (#533).
- The "buffering" state of a track no longer carries over to the next one, where it could look like a lost connection (#534).
- The same track played twice in a row counts as two listens, even with the screen off (#534).
- The app no longer waits for TIDAL to renew the session before answering, and signing out or in meanwhile is no longer undone (#534).
- Library export: a lost connection or session stops the export with its error, instead of writing one without the remaining playlists (#534).
- The listening time is completed again after importing a history or changing accounts, without restarting the app (#534).
- The layout of the home can always be saved, however many sections it has known (#534).
- Android: the remote control reconnects by itself when the computer went to sleep while it was connecting (#535).
- Desktop: on the local network, one device can no longer take every place of a Jam or of the remote control, nor keep a phone from finding the computer (#535).
- The listens reported to TIDAL no longer name Seaglass nor its version (#533).
- The wires of the signal path and the floating covers of Surrealism stop moving while playback is paused: less graphics work with nothing playing (#539).
- Long queues take less work to display (#539).
- A playlist changed twice in a row no longer shows an older order of its tracks (#540).
- The update prompt waits for "Now playing" to close instead of showing over it, out of the keyboard's reach (#540).
- Accessibility: reduced animations also apply to the lyrics' scrolling, Esc in a search field only empties it, the focus is kept when deleting a folder, and screen readers get the labels and states that were missing (#540).
- English: plurals, spacing, hours and units corrected; the filter of "Add to playlist" ignores accents (#540).
- Android: in driving mode, the pins are disabled while the phone controls the computer, instead of playing on the phone; a link shared to the app closes driving mode (#540).
- Desktop: “New code” also changes the address of this computer on the relay: a phone linked before can no longer send it anything from away. Away from home, that phone now says that the computer is unreachable until it is linked again.
- Settings › Themes has a "Customize" section: choose the style of the play button, the progress bar and the volume (thin, thick, dashes or with a handle), and light, regular or bold icons, for each theme (#527).
- Six more themes have both a light and a dark variant: Seaglass, Art Deco and Cassette in light, Surrealism, Solarpunk and Desert in dark. Choose Light or Dark in Settings › Themes (#513).
- chore: `pnpm demo:app --whats-new` opens the "What's new" dialog on the highlights of the next version (#515).
- Settings: a Themes tab for the gallery and the theme in use, and a Display tab for what goes for the whole app (language, size, animations, lyrics, easter eggs). They replace Appearance (#513).
- Choose Light, Dark or System above the themes: each one shows in that mode, the theme in use too, and System follows your device. Themes that only exist in the other mode come after (#513).
- Desktop: each theme keeps its own choice for the signal path and the next track in the player bar, and for the cover in the sidebar. "Apply to all themes" copies them to the others (#513).
- The colors suggested for the accent are deeper in light themes, where the bright ones could hardly be seen. A color already chosen does not change (#513).
- Seaglass and dark Alloy themes: the buttons at the top of "Now playing", and in Alloy the app name, can now be read whatever the cover and the accent color: their background is darker. In Seaglass, so can the liked heart and the icons beside it (#522).
- An accent color you choose can now be read in every theme: where it is text or an icon (title of the current track, liked heart, badges), it is darkened in light themes, or lightened in dark ones, just enough. Buttons, progress bars and switches keep the exact color (#520).
- Eight more themes have both a light and a dark variant: Studio, Terminal and Ship Computer in light, Atelier, Risograph, Aero, Estampe and Grand Hotel in dark. Choose Light or Dark in Settings › Themes (#513).
- Bauhaus, Risograph and Grand Hotel: texts that could not be read over the drawings of the backdrop now can, and the dark Alloy has its own thumbnail (#513).
- Selected tracks are easier to read in every theme: artist, album, duration, and the title of the current track (#513).
- Bauhaus has a dark variant, on black paper with cream rules: choose Light or Dark in Settings › Themes (#513).
- After an update, a "What's new" dialog shows the main new features, with a button to try them. Settings › About shows it again (#515).
- Desktop: the detailed signal path of Studio's player bar (source, decoding, output) can be shown in any other theme, or only the format in Studio too, in Settings › Themes (#512).
- Desktop: in the Studio theme, the format of the track shows in the player bar when the window is too narrow for the detailed signal path, instead of nothing (#512).
- Desktop: the color that says whether the sound is altered is easier to see in the player bar of the light Alloy theme (#512).
- Desktop: drag an album, a playlist or a mix from any page, or a playlist from the library tree, onto "Pinned" in the sidebar to pin it where you drop it (#505).
- Desktop: reorder the pins of the sidebar by dragging them, or with Alt+↑ / Alt+↓ (#505).
- The Suggestions button is outlined when off and solid when on, like the sleep timer: its state is clear whatever the accent color (#509).
- chore: `zbus` 5.19.3 (RUSTSEC-2026-0752, a D-Bus service that registers objects while it answers a call can lock up; Seaglass only registers its own at startup).
- Desktop: albums can be pinned to the sidebar, like playlists and mixes, and "Pin to sidebar" is in the right-click menu of albums, playlists and mixes (#505).
- Android: "Add to driving mode" is in the long-press menu of albums, playlists and mixes, and albums can be added too (#505).

## 0.9.0 (published 2026-12-31)

- Desktop: with several Discord accounts open on the computer, choose which ones show what you're playing, in Settings › Connections. Only the first account found shows it at first, the others stay off until you turn them on (#498).
- Desktop: the current line of the lyrics can show above the player bar, on every page. A click on it opens the full lyrics. Off by default, in Settings › Appearance or from the command palette (#474).
- Desktop: the Discord presence now reaches every Discord app signed in to your account, instead of only the first app found. With several of them, or another tool that connects to Discord, it could stay invisible, and come back after a restart (#493).
- Click the cover on an album page to see it large, then click again to zoom in on its details (#494).
- Desktop: the cover in "Now playing" enlarges the same way (#494).
- The frame shown when hovering a release in the feed surrounds its type and date instead of cutting through them (#487).
- Desktop: playlist folders are managed from the library tree of the sidebar: "New folder…" next to Playlists, rename or delete with a right click, and drag a playlist onto a folder to file it there, or onto "Playlists" to take it out (#469).
- "Undo" in the message after moving a playlist to a folder or out of it (#469).
- Desktop: "Library" opens as a tree in the sidebar: its tabs, your playlist folders and your playlists, one click away. Closed by default, and found as you left it at the next launch (#469).
- Deleting a playlist or a folder opened from the sidebar no longer stays on a page that does not exist anymore (#469).
- Desktop: in the header, a click on the name Seaglass opens Home, and a click on the version number opens Settings › About (#484).
- macOS: exclusive mode, in Settings › Playback once an output device is chosen: Seaglass reserves the device and sets it to the rate of each track, without going through the macOS mixer. New and not tried on an external DAC yet: tell us how it goes (#371).
- Windows: switching to an output whose own settings are in shared mode no longer opens it in exclusive mode for a moment (#371).
- chore: `pnpm demo:app` runs the real app on an invented catalog, without an account or sound.
- Desktop: the cover of the current track can move to the bottom of the sidebar, much larger. Off by default, in Settings › Appearance (#470).
- Desktop: "Now playing" reopens with the panel you left open, lyrics or queue. On a track without lyrics, the lyrics panel makes way for the usual layout and comes back with the next track that has some (#473).
- Suggestions can be turned on in a mix, a radio or an album played in order: the choice is for that list only, and the next one starts without (#475).
- A track that plays as a suggestion now says so: a badge and the list it was suggested in on "Now playing", and a small icon in the player bar, the mini player and driving mode (#476).
- Desktop: the mini player can show the lyrics, with a button next to the heart. They open under the controls, or above them when there is no room below (#477).
- Linux: the mini player has its intended size, it was too tall (#477).
- Desktop: the settings are a single gear icon at the top right. "Settings" leaves the sidebar and "About" the header: it is the last tab of the settings (#466).
- Desktop: one search instead of two, in the middle of the header. Its last row, "See all results for …", opens the full Search page with what you typed (#467).
- Desktop: icons in front of Home, Feed and Library in the sidebar (#468).
- Desktop: the buttons on the right of the player bar no longer cover the end of the progress bar and the duration, whatever the size of the window. The audio format is now above them, also in a small window, and the playback buttons stay in the middle more often (#471).
- Solid Previous and Next buttons, larger Shuffle and Repeat, and a speech bubble instead of a microphone for the lyrics (#472).
- Android: a gear instead of sliders for the settings (#466).

## 0.8.0 (published 2026-12-29)

- Jam: a vote to skip that arrives just as the track ends no longer skips the next one, a vote that failed can be cast again, and asking for fewer votes counts those already cast (#457).
- Jam: excluding a guest, closing additions or refusing albums now also stops what a guest was adding at that moment (#457).
- Jam: on the guests' page, the lyrics follow the track change at once and close when the Jam ends, and the blind test countdown is right on a phone whose clock is off (#457).
- Desktop: turning the remote control off now also disconnects the pages and phones already following the player (#457).
- Desktop: changing the relay in the settings applies to handoffs at once. Phones already linked must be linked again to reach the computer away from home (#457).
- Desktop: calls copied from the local network and sent again are now limited, and block the device that sends them (#457).
- Android: linking another computer, or unlinking one, is safer if the app is closed in the middle, and the remote control goes on with the new computer or code at once (#457).
- When the log of the previous launch cannot be put aside, the app still keeps a log and reports crashes (#457).
- After signing out or changing account, the connection that tells who is listening on TIDAL closes at once: the former account can no longer pause the playback of the new one (#456).
- Playlists: a page opened just after a change no longer keeps the former tracks until the next change (#456).
- Liked mixes are all read, and their hearts are right even with several pages of them (#456).
- Playlist folders: when only some playlists could be filed in a new folder, the message says so and the folder shows up, instead of looking as if it had not been created (#456).
- "Feed": a followed artist who cannot be read no longer leaves releases out for 30 minutes (#456).
- Removing tracks far apart in a very long playlist is faster (#456).
- The listening history is synced again from the start after a change of account, and is no longer exchanged between a phone and a computer signed in to different accounts (#456).
- The library export also says when the tracks of a playlist were cut at 10,000 (#456).
- Listening stats: when TIDAL does not answer, the missing details of old listens are asked for again at the next visit instead of the next launch (#456).
- Desktop: the window no longer freezes while an update is being installed, and closing the app in the middle waits for it (#456).
- Custom smart playlists with a rule on liked tracks open faster when they start from the listening history (#456).
- The hi-res edition of a track is also looked for when TIDAL gives no ISRC for it (#456).
- Windows: a position chosen in the system's media controls is now followed, and these no longer keep showing the last track once nothing is loaded (#459).
- Linux: a notification of a new release no longer gets lost after the session bus was restarted, and a click on it always opens the release (#459).
- Linux: the Discord presence also finds a Discord installed from Flatpak or Snap (#459).
- macOS: going back quickly to the previous album no longer leaves the system's player without a cover, and a cover it cannot read no longer risks closing the app (#459).
- Desktop: changing any setting no longer turns the global shortcuts off and on again, which could miss a key pressed at that moment (#459).
- Desktop: in the Alloy, Cyberpunk and Title Sequence themes, the offer to switch to the hi-res edition and the message about an mpv that cannot start are visible again (#460).
- Esc always closes what is on top, one thing at a time, wherever the focus is: it did nothing in a dialog while it was working, or closed the view under it (#460).
- Following a link in "Now playing" opened from the notification or the taskbar now opens that page, instead of the album or playlist being played (#460).
- Android: opening the player from the notification leaves the driving screen, and Back closes the player before it (#460).
- Desktop: a shortcut with one more key held (Ctrl+Alt+↑, Ctrl+Shift+A) no longer runs the one without it: the global volume shortcuts changed the volume twice (#460).
- Signing out: an error is now shown, two clicks count as one, and the blind test no longer keeps the list chosen with the previous account (#460).
- Blind test: the number of rounds offered matches the list chosen (#460).
- Long lists: removing tracks no longer sends a list that gets under 500 tracks back to the top (#460).
- An empty smart playlist can be pinned, and a computer linked while you leave the settings page stays linked (#460).
- Many smaller fixes: releases without a date, credits naming someone twice, focus after closing the command palette, progress bar held while the track changes, values out of range in the equalizer and in smart playlists, late error messages of a page already left (#460).
- An error of the track playing until then no longer skips the one you just started (#455).
- Automatic radio: pausing while it is on its way now holds, instead of the music starting by itself a moment later (#455).
- When another device starts playing on your account, a track that was about to start here no longer starts over it (#455).
- Desktop: a track that is still loading no longer starts on the speakers when the headphones are unplugged (#455).
- Desktop: moving in a track right after starting it now goes where you asked (#455).
- Desktop: changing output with its own settings for each device no longer mixes the settings of the two, nor cuts the sound several times (#455).
- Desktop: when mpv cannot start, the error shows at once (#455).
- Blind test: a track shorter than its clip, or one that ends once revealed, no longer upsets the game, and when a track that cannot be played is replaced, everyone answers again (#455).
- A queue that is over, continued on another device, starts its last track over instead of ending at once (#455).
- Listening history: a track heard with the phone asleep now counts (#455).
- Android: paused during a connection loss, or while a track was loading, playback can be resumed from the notification and the earbuds for 10 minutes, as after any pause (#458).
- Android: the notification and the car no longer show repeat as off when it is on (#458).
- Android: the widget asks again for a cover it could not load (#458).
- Android Auto: long pinned playlists scroll without being read from TIDAL again at each page (#458).
- Android: signing out reports an error if the sign-in could not be erased from the phone (#458).
- Desktop: the player bar can show the next track, under the current one or next to it with its cover in a large window; a click on it opens the queue. Off by default, in Settings › Appearance (#444).
- Desktop: quitting the app during an online Jam closes it at once for the guests, instead of leaving them waiting for the host for 30 minutes (#449).
- Android: the notification and the lock screen keep a title and a cover when a track follows another without a gap (#451).
- chore: the tests of the linked computer found at a new address no longer disturb each other when they get the same port (#452).
- Playlists: a change whose answer was lost (connection cut at the wrong moment) is looked up before going on, so that "Continue" no longer makes it twice and "Undo" no longer leaves it out (#450).
- Android: swipe the cover in "Now playing", or the mini player, to the left for the next track and to the right for the previous one. Swipe down to close "Now playing" (#439).
- Desktop: the player bar of the Studio theme shows the average bitrate, and its audio chain no longer overlaps in a narrow window (#443).
- Linux: a malformed message from another program can no longer stop the media keys and the notifications until Seaglass is restarted (#424).
- chore: a few unused exports and leftovers are gone (#434).
- Android: Back closes the playlist and smart playlist editors and "Clean up" instead of leaving the page and losing what was entered (#416).
- Android: the title, the artist and the cover no longer disappear from the notification, the lock screen and the car when a track starts (#417).
- Android: during a connection loss with the screen off, the notification stays and playback resumes when the connection is back (#418).
- Android: once Android has stopped playback in the background, the widget opens the app instead of a Play button that did nothing or played without a notification (#419).
- Android: the progress and the lyrics wait while a call or the assistant interrupts the music (#420).
- Android: a TIDAL link shared as formatted text opens too (#421).
- Closing a dialog before its answer comes (playlist and smart playlist editors, "Clean up", "Add to a playlist", "Move to a folder", folder deletion) no longer changes or closes the page or dialog opened since (#415).
- Linux: a click on a notification is no longer lost at times (#429).
- macOS: a cover that failed to download is asked for again in Control Center (#430).
- Suggestions have their own button in the player, next to the sleep timer, and also work without shuffle. The shuffle button is on or off again (#438).
- Suggestions also come when you skip tracks quickly or pick them one after the other in the same list (#437).
- Desktop: the title in the player bar opens the album (#440).
- Keyboard: removing a track from the queue or choosing an entry of a menu no longer loses your place in the page (#413).
- Keyboard: the arrows on the progress bar move by 5 s (#414).
- Playback settings: two settings changed one right after the other are both kept, and so are the rules of a Jam (#428).
- Jam: stopping an online Jam ends it for the guests at once (#410).
- Jam: guests can vote again to skip a track that comes back (#431).
- Signing in with another account now starts afresh: the queue, the listening and search histories, the pinned items, the sorts, the custom smart playlists and the Last.fm and ListenBrainz accounts of the previous one are cleared, even when its session was lost. Signing out and in again with the same account keeps its histories (#408).
- Importing a playlist no longer takes a live, instrumental, acoustic or remix version for the wanted track (or the other way around): it goes under "To check", and the right version comes first (#403).
- "Undo" after removing several tracks from a playlist puts back all it can: a track TIDAL refuses is skipped, and after an error "Continue" puts back the rest. A removal stopped halfway can be undone too (#402).
- Cleaning up a playlist: replacing a track no longer risks losing both the old one and the new one when the connection drops at the wrong moment (#427).
- A like or a "Save for later" made while the library is loading no longer disappears from the screen, and a list changed during its own loading is read again (#425).
- "Undo" after removing a favorite or an item saved for later always puts it back, even if it was added again or the change was still being sent (#426).
- "Save for later" no longer hides items, nor do the stats lose the pictures of artists, when TIDAL asks to slow down (#409).
- The messages of a playlist clean-up follow the language of the app (#432).
- Desktop: a track heard to its end no longer starts over at times with "Connection lost, retrying…" (#435).
- Desktop: when mpv stops for good, playback now shows as paused instead of going on without sound, and a track asked for just before mpv is restarted now starts (#407).
- At the end of the queue, the remote control and the Jam guests see Play instead of Pause, and can start playback again (#404).
- Desktop: with the Discord presence on, pausing and resuming quickly no longer keeps a processor core busy (#405).
- "Add to a playlist" no longer erases what you type when the playlist folders arrive, nor reads them again without end when they cannot be read (#400).
- "Undo" after removing a track puts it back in its own playlist, even if another one was opened meanwhile (#401).
- Desktop: clicking twice on a button of a track row ("Add to queue", "Play next", ✕ in the queue…) no longer starts the track (#411).
- Desktop: Space opens the focused drop-down list instead of pausing playback, and "/" no longer opens Search behind an open dialog (#412).

## 0.7.0 (published 2026-12-28)

- macOS: first version, for Macs with an Apple chip and macOS 15.8.1 or newer. It then updates itself, like on Windows and Linux (#371).
- chore: the test nonces of the sealed calls are no longer written as literals, which code scanning took for hard-coded ones.
- chore: Desktop: the last events mpv sends before it stops are no longer lost, which also made a test fail at random (#391).
- When your router gives the linked computer another address, the phone finds it again on the local network, instead of saying "computer unreachable" until you link it again. Seaglass must be up to date on both (#388).
- Android: on Android 17, linking and controlling the computer works again: the app now asks for access to the local network, which Android blocks by default, instead of saying that the computer is unreachable (#385).
- Android: when the linked computer cannot be reached, the message also says to check its address and its firewall (#385).
- Desktop: the address and QR code of the remote follow the computer's network, instead of staying those of the launch (#385).
- Queue: after Previous, Next no longer replays or skips tracks when the list holds the same track twice, or shares a track with the list played before (#384).
- Queue: going back with Previous past a track added to the queue, then forward again, no longer plays the following track twice (#382).
- Suggestions while shuffling: press the shuffle button a second time, and a similar track that is not in the list plays after every 3 tracks of a shuffled album, playlist or liked tracks (any number from 1 to 50, in Settings › Playback). In a playlist, they are chosen to go with the whole playlist. They are marked in the queue, where you can remove them, and your playlist is never changed (#379, #390, #394).
- Linux: themes keep their colors and fine patterns: Surrealism's sky, the scanlines of Terminal and Acidwave, progress bars (#371).
- macOS: themes keep their colors and fine patterns there too, and titles and numbers use fonts every Mac has (#371).
- macOS: media keys, what is playing in Control Center and on the lock screen, notifications of new releases, and the system's language (#371).
- macOS: ⌘ shortcuts, menus in the app's language, and closing the window keeps the music playing: the Dock shows it again (#371).
- Linux: the library export hint no longer shows a Windows path (#371).
- chore: macOS: the app is built with mpv inside, for testers, and mpv stops with it (#371).
- chore: macOS: the code compiles and its tests run there, nothing to install yet (#371).
- Library: albums can be sorted by duration, which is then shown under each cover (#369).
- Save for later: albums and playlists can be filtered and sorted (date added, title, duration, and artist or year for albums), with buttons to show only the albums or only the playlists; the artists have their own section (#369).
- Android: when Android refuses an update because it could not verify the app's developer, Seaglass now says why and links to a guide, instead of showing nothing (#367).
- Equalizer: the sound follows the slider while it moves, without clicks (#364).
- Desktop: equalizer computed in 64 bits, so that a band at 0 dB leaves the sound untouched (#364).
- Equalizer: a slider for each band, from bass to treble. A new profile starts with ten bands; the filter table and the preamp are under "Detailed settings" (#364).

## 0.6.0 (published 2026-12-26)

- Lists of more than 500 tracks open at once, scroll more smoothly and use far less memory: only the tracks around the screen are drawn (#345).
- Library: albums, artists and playlists can be filtered and sorted (date added, title, artist, year, number of tracks), and each tab remembers its sort; a filter also finds the playlists filed in a folder (#343).
- Settings: the long Application tab becomes four, Connections, System, Data and About; About opens straight on it (#343).
- Desktop: "Export library" also saves your listening history, and Settings › Data can import it back without counting a play twice (#346).
- Back returns to where the page was scrolled instead of its top (#341).
- Album page: the artist and the HI-RES badge are no longer repeated on every track, only shown where they differ; no more empty space before the titles (#343).
- Track lists: the title is again larger and brighter than the artist under it, and a long one stays on one line (#341).
- Lists: choosing a sort starts in its natural direction, titles from A to Z and the latest first (#343).
- The scrollbar of a track list no longer changes size while scrolling down (#345).
- The blind test button has a game icon and its name instead of a question mark (#343).
- Clearing the listening history in Settings › Data now asks for confirmation (#346).
- A queue of more than 2,000 added tracks is no longer lost at the next launch, nor refused when playback moves to another device; the queue takes 10,000 added tracks and says so when it is full (#350).
- Settings that cannot be read at launch are no longer replaced by the defaults at the next change (#350).
- Playback handoff and history sync work again through the relay when the clocks of the phone and the computer are more than five minutes apart (#350).
- The app's log goes on when its file cannot be archived (#350).
- An album or the player bar no longer breaks when several artists of a track have no page on the service; their names are plain text there too (#348).
- Closing a playlist before it has loaded no longer shows its error on another page (#348).
- Jam: on the guest page, the volume slider follows the host again after a gesture that changed nothing, and lyrics no longer close when the track changes quickly (#348).
- Signing in with another account no longer shows anything of the previous one: last page visited, home, library, favorites, folders or feed (#349).
- The feed is only marked as read once it was actually displayed (#349).
- Play starts the last track over once the queue has ended: it was loaded at its end and stopped again at once (#344).
- A setting written by another version of the app no longer resets all the others (theme, pins, sorts, home page, playback) (#341).
- Android: reopening the app within a second of swiping it away no longer leaves a blank screen (#351).
- Android: an update prepared while you are in another app now asks for its confirmation when you come back, instead of never (#351).
- Android: scanning a QR code works again after the app was closed just as the scanner opened (#351).
- Linux: without a system keyring, listens no longer pile up for a ListenBrainz or Last.fm account that cannot be read (#352).
- Desktop: a very large listening history file is imported with much less memory, keeping its most recent plays (#350).
- chore: scrobbling accounts are read, connected and removed one at a time, and the Windows taskbar buttons release COM with the window (#352).
- chore: stricter checks on what a relay or a linked device sends, and less detail in the logs (#354).
- chore: unit tests of the player as a whole (loading, gapless, errors, lost connection, automatic radio, exclusive mode, one stream per account), with a recorded engine and no network (#344).
- chore: every pull request that touches the interface is compared on screen with its base, in the 25 themes (#342).
- chore: a pull request brings its release note as a file in `changes/`; the version number and publication date are set when the release is prepared (#340).

## 0.5.238 (published 2026-12-23)

- Android: the menu of a track stays open when it is opened while the on-screen keyboard is showing (#334).

## 0.5.237

- Android: "Scan QR code" opens the scanner instead of always answering that it is unavailable (#178).

## 0.5.236

- Android: on mobile data, skipping a track within its first 30 seconds uses about a third of the data it did: only its first minute is loaded until then. Nothing changes on Wi-Fi (#276).

## 0.5.235

- Android: updates are half the size to download, about 11 MB instead of 24; the installed app takes about 8 MB more (#314).

## 0.5.234

- Faster start: the app opens at once on the home page of the last launch, then brings it up to date. Without a network, it opens on what it kept (home, playlists, library) instead of the sign-in page, and signs back in by itself (#310).
- Library: a tab that could not be loaded no longer asks again without pause (#310).

## 0.5.233

- Library: the number of items of each tab shows as soon as the library opens, without opening the tab first (#328).

## 0.5.232

- Android: the mini player and the navigation come back when Back closes the keyboard (#325).

## 0.5.231

- Liked tracks: no longer downloaded whole at their first opening after each launch when nothing changed (#309).

## 0.5.230

- Faster start: the session is restored while the page loads, with one request less to wait for before the home page (#310).

## 0.5.229

- Android: changing the system's font or display size no longer sends the app back to the home page (#315).

## 0.5.228

- Android: the loaded part of the progress bar is updated together with the position, instead of up to a second later (#311).

## 0.5.227

- Library and playlists: with thousands of tracks, the page is lighter to update, and a list read again without any change no longer freezes it for a moment (#308).

## 0.5.226

- Long lists: moving or removing a track, or a list read again, keeps your place in the page; sorting and filtering respond faster (#307).

## 0.5.225

- Search: a title typed without its accents ("despecha") no longer ends up behind its unaccented namesakes (#304).

## 0.5.224

- Playlist import and links from other services recognize titles and artists written without their accents ("Deja Vu" by "Beyonce") (#293).

## 0.5.223

- New releases are checked shortly after signing in, or once the session is back after an offline start, instead of up to 6 hours later (#295).
- Scrobbling starts once the system's keyring opens, instead of staying off until the next launch; the listens made meanwhile are sent (#295).

## 0.5.222

- "Clean up" no longer says "no other version" for tracks it did not look up, and adding many tracks to a playlist says how many went in when it stops halfway (#294).
- The hearts are right again after liking or unliking a large selection fails partway (#294).

## 0.5.221

- Importing a playlist no longer stops at the first network error: the request is tried again, and a track that still fails is listed as "Not looked up" instead of losing the whole import (#292).

## 0.5.220

- A pin, the home layout or a list's sort is no longer lost when another setting changes at the same moment, and two items pinned quickly are both kept (#291).

## 0.5.219

- A 403 from a proxy, a VPN or a firewall no longer signs the user out: only TIDAL's own refusal does (#290).
- The "playing on another device" connection comes back within a second after a long session, and starting playback no longer waits for its next retry (#290).

## 0.5.218

- A track that cannot be played, alone or last in the queue, no longer leaves the previous one playing where Pause could not reach it (#289).
- Play tries a lost connection again at once, a late automatic radio no longer interrupts a track started meanwhile, and removing the next track just as it starts no longer cuts the sound (#289).

## 0.5.217

- Validation errors from the app's commands now follow the app's language (#272).
- chore: serde 1.0.230 in the manifests, `unsafe` hardening in the network address and taskbar icon code, French left in comments translated, three modules split along their seams (#272).

## 0.5.216

- Android: lighter track lists and smoother scrolling: rows only build what the phone shows, list images decode in the background, and the reorder gesture no longer holds up scrolling in the queue (#277).
- Android: the context menu stays clear of the system bars and the keyboard and has larger items; the progress bar is easier to grab, and the end of a list can be scrolled above the keyboard (#277).

## 0.5.215

- Android: less battery while paused or stopped: the player no longer wakes every second when idle, TIDAL's "playing elsewhere" connection closes 15 s after playback stops, and a flat equalizer profile keeps hardware decoding (#276).
- Android: after swiping the app away and reopening it, the linked computer's controls resume (#276).

## 0.5.214

- Android: after swiping the app away and reopening it, signing in, scanning a QR code, drive mode and the keyboard height work again; non-FLAC playback no longer crashes on Android 7 to 9, and a Keystore hiccup no longer erases the sign-in (#268, #275).
- Android: the sign-in page cannot be captured and leaves nothing behind, backups skip logs and web data, crash reports hide linked-computer links, and other apps get fewer player controls (#268, #278).

## 0.5.213

- "Now playing" no longer stays open after signing out or losing the session, and two quick changes to the appearance or app settings are saved in order (#271).
- The browser remote's sliders follow the computer again after a cancelled gesture, and Pause no longer moves the progress bar back (#271).

## 0.5.212

- Hardened the local network remote and the linked phone: a clock correction is only taken from the computer's sealed answer, forged packets count as failed attempts, answers read by the phone are capped, a new remote code also closes the open state streams, link pre-fills only accept IP addresses, and stream URLs must be HTTPS (#270).
- Links opened with `seaglass://` no longer leave their code in the log, and the online Jam relay's refusals are shown in the app's language (#270).

## 0.5.211

- Fixed a track sometimes skipped, or started at the wrong position, right after choosing it, Pause while a track loads now cancels the load instead of restarting it, a lost connection after a seek or a Repeat One loop is no longer taken for the end of the stream, and the play log and scrobblers back off properly when their queue cannot be sent or cleared (#269).
- Desktop: mpv that never answers at launch no longer freezes the player, the tray menu follows a language change at once, and Discord presence finds a running Discord past a stale pipe (#269).

## 0.5.210

- Fixed horizontal card shelves and Appearance rows picking up track-row hover styles in several themes, and Acidwave now highlights only the hovered card's title (#267).

## 0.5.209 (published 2026-12-17)

- chore: the Android plugin's four deprecated Media3 1.11 calls replaced by their successors, with no change in playback, and a Kotlin warning in the plugin now fails the build (#259).

## 0.5.208

- chore: Gitea issue numbers in the code and docs written `gitea#n`, so that a bare `#n` is always a GitHub one (#247).

## 0.5.207

- chore: Android Auto's Rust module split into its tree and its Android glue, and a malformed library answer fails the car's request instead of leaving it waiting (#249).

## 0.5.206

- Android: the car library (pins and their tracks) only answers Android Auto and the system, no longer any app installed on the phone (#245).

## 0.5.205

- chore: `serde` 1.0.230, the yanked 1.0.229 replaced (#248).

## 0.5.204

- Android: Android Auto. Seaglass shows up as a car media app with its controls, and the pins can be browsed and played from the car screen while the app is running on the phone (#204).
- chore: `vite` 8.3.7, for an advisory on its development server reachable from the network (build tool only, nothing changes in the app) (#257).

## 0.5.203

- Lost connection: the track is loaded again where it stopped (after 1, 2, 4, 8 then 16 s), then paused, instead of moving on silently with the rest missing (#238).

## 0.5.202

- Queue: "Play next" and "Add to queue" on one track show a toast naming it, from the row buttons and the context menu; the toasts say "will play next" or "added to the queue" (#239).

## 0.5.201 (published 2026-12-10)

- Themes: drop the duotone icon fill; Acidwave, Cyberpunk and Riso use bold icons.

## 0.5.200 (published 2026-12-09)

- Desktop: the browser remote control page lays out its player again: track, position bar, playback buttons and volume each on their own row, instead of overlapping and running off the edge on a phone (#230)

## 0.5.199

- Desktop: the browser remote page encrypts its calls to the computer on the local network too, so its code no longer travels in clear on a shared Wi-Fi (#227)

## 0.5.198

- Once the linked computer has answered encrypted calls, the app refuses to go back to unencrypted ones with it, even after a restart or a new link (only Unlink resets it), so a device posing as it on the network cannot make the code travel in clear (#226)

## 0.5.197

- The app's calls to its linked computer on the local network (remote control, handoff, history) are now encrypted, so the remote's code can no longer be read on a shared Wi-Fi; a computer not yet updated is still reached as before (#220)

## 0.5.196

- Android: the QR scanner only links a computer on the local network, like the `seaglass://link` pre-fill; an address typed by hand stays free (#215)
- Desktop: at a gapless track change, the last position of the previous track can no longer show on the new one for a moment, nor preload the next track early (#216)
- Desktop: the mouse side buttons go back and forward between pages, and Alt + → goes forward again to a page left with Back (#222)
- chore: the relay reports its version and commit on `/version` (relay 0.2.0) (#217)
- chore: linking and the remote control's connection to the PC move into their own files (#218)

## 0.5.195

- Atelier: warning text (signal path verdict, import and audio output notices) is a little darker, for a wider contrast margin (#221)
- chore: the accessibility audit waits for the preview to open the view asked for, then runs late entrance animations to their end instead of freezing them mid-fade (#221)

## 0.5.194

- "Save for later" button in the header of playlist and artist pages, next to the heart (#212)

## 0.5.193

- The log now says why the saved session could not be resumed at launch (TLS refused, DNS, connection…), not only the "no TIDAL session" that follows (#210)

## 0.5.192

- Android: hi-res tracks (Max quality) now play in 24-bit instead of being decoded to 16-bit (Media3 float output, FLAC decoded by Android's own decoder since Samsung's mishandles it); the equalizer moves in front of the audio sink to keep working (#208)

## 0.5.191

- Android: offer Play services update/enable dialog when QR scan fails on a resolvable error, add "Open in Seaglass" on the web remote (`seaglass://link`), and split manual computer linking into separate address (remembered) and self-formatting code fields (#202)
- chore: update `serde_json` to 1.0.157 (RUSTSEC-2026-0649, RUSTSEC-2026-0650, RUSTSEC-2026-0659)

## 0.5.190

- Android: wrap long Linked computer action buttons below their description at phone width instead of squeezing the text (#205)

## 0.5.189 (published 2026-12-06)

- chore: derive remote `GuestTrack::coverLarge` in Rust instead of the frontend and match TIDAL image paths in the website demo fixture check

## 0.5.188 (published 2026-12-06)

- Android: add an opt-in setting to adjust the linked computer's volume in 5% steps with hardware volume buttons while the app is open, with a floating HUD and debounced updates (#192)

## 0.5.187

- Desktop: push playback state changes immediately to remote control and Jam clients via a player change watch channel, enable `TCP_NODELAY` on SSE streams, and lower idle remote resync polling to 10 s (#189)

## 0.5.186

- Android: fade in a top scrim when scrolling in Now playing so the top action buttons stay readable over dark covers (#191)

## 0.5.185

- Android: move the playback device button from the header to the mini player and tighten mobile header action spacing so wide theme wordmarks never collide (#186)

## 0.5.184

- Android: keep a minimum 6 px top margin below the status bar for themes without shell gaps (Studio, Atelier) so the wordmark clears the front camera (#190)

## 0.5.183

- Themes: replace translucent gradient washes in Acidwave and Cyberpunk active/hover entries with full-opacity marks and dedicated Android bottom-bar styles (#188)

## 0.5.182

- Android: scope sidebar navigation styles to `.sidebar-nav` across all themes so Desert and other themes no longer affect the phone bottom bar (#187)

## 0.5.181 (published 2026-12-06)

- Android: control the linked computer's playback and queue from the app through a unified device picker (#176)

## 0.5.180

- Android: download Google's QR code scanner module on demand via `ModuleInstallClient` with progress feedback and separated retryable/unavailable/generic errors (#178)

## 0.5.179

- Themes: match icon weights and styles (light, regular, bold, duotone) per theme via Phosphor Icons, use a dedicated back arrow icon, and fill active Android navigation tabs (#181).

## 0.5.178

- Signal path: theme treatment for Seaglass (album-tinted card and wire edges), Midnight (OLED black with 1 px wires), Estampe (framed print plate), and Solarpunk (botanical card with green-to-gold clean wires) (#175)

## 0.5.177

- Signal path: stack stages along a continuous vertical rail on narrow screens, move the verdict and short reason to the card header, highlight the stage that degrades the signal, and apply monospace strictly to numbers and formats (#174)

## 0.5.176 (published 2026-12-05)

- Audit follow-up: fix Svelte view async staleness/unmount races, clear all per-account UI caches on sign-out, pause idle backdrop animations and gate compact player signal-path rendering, harden `site/`, release scripts, and `e2e` driver signature checks, SHA-pin CI actions, and update `pin-project-lite` (#168)

## 0.5.175

- Audit follow-up: coalesce TIDAL cold loads and prevent parallel 429 escalation, bound hi-res caches, add SQLite `busy_timeout`/indexes and `spawn_blocking` offloading, harden scrobbling retries/parsers, fix Windows log rotation, and serialize settings/integrations off actor threads (#167)

## 0.5.174

- Audit follow-up: eliminate mpv IPC backpressure deadlocks, allocate per-launch pipes/sockets and clean up orphan processes, guard playback state/seek/blind-test/recovery races, validate restored SQLite queues, and trim 4 Hz telemetry clones (#166)

## 0.5.173

- Redact WebSocket URLs, userinfo, and fragments in logs, and redact URLs in Android crash and exit reports (#165).
- Android: fix in-app APK installer for Android 14+ (`InstallStatusReceiver`), ensure `PlaybackService` starts on resume, guard `RemotePlayer` seeks, serialize media session updates, and harden WebView sign-in (#165).

## 0.5.172

- Harden handoff route validation, local Jam/remote HTTP headers against DNS rebinding, relay WebSocket message/concurrency limits, sync track/album sanitization, external link response bounds, and CSV export formula cells (#164).

## 0.5.171

- Android: in "Now playing", the "next ready" mention no longer runs out of the signal path box: it wraps onto the line below when it does not fit (#162).

## 0.5.170

- Custom smart playlists built from rules (play count, not played for, liked period, followed artists, hi-res, explicit, sort and limit), with the four built-in lists available as templates (#153).

## 0.5.169

- Last.fm scrobbling alongside ListenBrainz, with the same offline queue: connect from Settings › Application (#154).

## 0.5.168

- chore: split `NowPlaying`, `BlindTest`, `EqualizerSettings` and `TrackRow` along natural seams (#155).

## 0.5.167

- The update address in Settings › Application wraps on narrow screens instead of pushing the automatic updates switch off a phone screen (#148).

## 0.5.166 (published 2026-12-03)

- Android: updates can come from the project's GitHub releases: the app accepts an APK attached to a release of the repository it reads (#141).

## 0.5.165

- Android: the playback engine (Media3) is updated, and the player sleeps again while its audio buffer is full, using less battery with the screen off (#138).

## 0.5.164

- Android: on a cold start, the app waits until its connection to the backend accepts commands (a WebView race found in #114) instead of retrying three times, and still falls back on the phone layout if it never does (#114).

## 0.5.163

- Desktop: in a narrow window (200 % scaling, small screens) the player bar no longer overlaps itself: the signal chip, then the mini player button, give way and the volume slider gets shorter; a page's header buttons wrap instead of leaving the screen (#113).

## 0.5.162

- Screen readers: the playing track in lists and the sidebar's current page are marked as current, "Now playing" takes focus and keeps it until closed, a change of track you make (Next, Previous, a track picked) is announced, the feed badge reads "1 new" and the accent colors have names (#113).

## 0.5.161

- chore: end-to-end smoke tests on Windows, run in CI: the real app against a fake TIDAL server and a fake playback engine, built with the `e2e` feature (#111).
- Atelier: the HI-RES badge of the home's featured album stays readable whatever the album's color (#111).

## 0.5.160

- TIDAL Rewind: the year's mix shows its cover, comes first in the home's Shortcuts while Rewind runs, next to a card that opens your Rewind in the browser; the mix's page has a "See my Rewind" button (#129).

## 0.5.159

- Dialogs keep keyboard focus inside them and give it back to the button that opened them when they close, and screen readers read the playback position as "1:23 of 3:48" (#113).

## 0.5.158

- Secondary text and accent colors are a little darker or lighter in twenty themes, so that every text reaches the WCAG AA contrast ratio (#113).

## 0.5.157

- The active pinned item of the sidebar is readable again in the Générique, Hôtel and Onboard themes, and the "Up next" tracks of "Now playing" are announced by their visible title (#113).

## 0.5.156

- Desktop: during playback, the progress bar and the themes' animations no longer redraw the window on every frame of the screen: the animations now move about ten times per second, which divides by about three the processor time taken during playback (#120).

## 0.5.155

- Windows: minimized or hidden in the notification area, the window no longer keeps redrawing during playback, which used about two thirds of a processor core and the graphics card for nothing (#121).

## 0.5.154

- chore: the remaining IPC types (library, history and recap, blind test, Jam, remote control, linked computer, import, relay, ListenBrainz) are now generated from Rust, with no change in behavior (#112).

## 0.5.153

- chore: the catalog page IPC types (album, artist, playlist, mix, radio, search, home and feed, lyrics, track info and credits) are now generated from Rust, with no change in behavior (#112).

## 0.5.152

- chore: the settings IPC types (`UiSettings`, `PlaybackSettings` and the types they hold, `AudioDevices`, `GlobalShortcutsStatus`, `QualityCap`, `Lang`) are now generated from Rust, with no change in behavior (#112).

## 0.5.151

- Android: the linked computer can be set by scanning the QR code of the PC's remote (#115).

## 0.5.150 (published 2026-11-27)

- chore: the comments of the translation dictionaries and of the language module are in English too (#8).

## 0.5.149

- chore: Android: audio offload and the requests that open the app (share, drive mode, pins) move out of the playback engine's file (#45).

## 0.5.148

- chore: the remote control page's script is split into one file per area, still served as a single `remote.js` (#45).

## 0.5.147

- chore: the Jam guest page's script is split into one file per area, still served as a single `jam.js` (#45).

## 0.5.146

- The last messages that stayed in French for everyone are now translated: the "no update ready" error, the crash report (in English, to paste into an issue) and the installer's description (#8).
- Android: the toast for a refused update follows the system language (#8).

## 0.5.145

- chore: the last French comments and log messages (build script, capabilities, icons, mpv and installer config, and a final sweep of `src-tauri/src/` and `src/`) are now in English, with no change in behavior (#8).

## 0.5.144

- chore: the comments and log messages of the native Android code (`plugins/seaglass-mobile/`, `gen/android/`) are now in English, with no change in behavior (#8).

## 0.5.143

- chore: the comments and log messages of the Jam module (`jam/`, with its guest page and remote control) are now in English, with no change in behavior (#8).

## 0.5.142

- chore: the comments and log messages of the TIDAL module (`tidal/`) are now in English, with no change in behavior (#8).

## 0.5.141

- chore: the comments and log messages of the Tauri commands (`commands/`) are now in English, with no change in behavior (#8).

## 0.5.140

- chore: the comments of the rest of the components (`components/`, M to Z and `backdrops/`) are now in English, with no change in behavior (#8).

## 0.5.139

- chore: the comments of the components (`components/`, A to L) are now in English, with no change in behavior (#8).

## 0.5.138

- chore: the comments of the shared frontend code (`lib/`, outside `mock/`, `stores/` and the dictionaries) are now in English, with no change in behavior (#8).

## 0.5.137

- chore: the comments of the themes (`themes/`) and `app.css` are now in English, with no change in behavior (#8).

## 0.5.136

- chore: the comments and logs of the player (`player/`) are now in English, with no change in behavior (#8).

## 0.5.135

- chore: the comments and logs of the top-level Rust modules and `logs/` are now in English, with no change in behavior (#8).

## 0.5.134

- chore: the comments of the views (`views/`) are now in English, with no change in behavior (#8).

## 0.5.133

- chore: the comments and logs of the frontend stores (`lib/stores/`) are now in English, with no change in behavior (#8).

## 0.5.132

- Errors of links from other services (Deezer, Spotify, Apple Music) and of the history sync with the linked computer are now shown in the app's language instead of always in French (#8).

## 0.5.131

- chore: the comments and logs of the handoff with the linked computer (`handoff/`) and of the links from other services (`foreign/`) are now in English, with no change in behavior (#8).

## 0.5.130

- chore: the comments, logs and technical error details of the system integrations (`integrations/`: SMTC, MPRIS, notification area, Discord, ListenBrainz, notifications, Android media session) are now in English, with no change in behavior (#8).

## 0.5.129

- chore: the icons of the taskbar thumbnail buttons (`integrations/thumbbar/`) move to a file of their own, and the module's comments and logs are now in English, with no change in behavior (#45).

## 0.5.128

- chore: the queue's IPC types (`QueueView`, `QueuePart`, `PlaySource`, `RadioSeed`, `SmartList`) are now generated from Rust, with no change in behavior (#44).

## 0.5.127

- chore: the comments, logs and technical error details of the mpv engine (`mpv/`) are now in English, with no change in behavior (#8).

## 0.5.126

- chore: the shell's logic (session, open panels, Android Back, outside requests, keyboard shortcuts) moves out of `App.svelte` to `src/app/`, with no change in behavior (#45).

## 0.5.125

- chore: the comments and logs of the local database (`store/`) are now in English, with no change in behavior (#8).

## 0.5.124

- chore: the Jam's guest search, Pushkin's connection lifecycle and the blind test's clip handling move to their own files, with no change in behavior (#45).

## 0.5.123

- chore: the Jam and remote control backends, the remote's command parsing, the player's transport controls, the favorites and the playback and system settings commands move to their own files, with no change in behavior (#45).

## 0.5.122

- chore: the player actor, the TIDAL models and client, the phone's handoff link and two large test suites are split into smaller files, with no change in behavior; a few technical error details are now in English (#45).

## 0.5.121

- chore: the Settings page is split into one component per group of settings, and its strings into one file per tab, with no visible change (#45).

## 0.5.120

- Desktop: the remote's code and the handoff key now live in the system's credential store, like the TIDAL session, instead of the settings database; existing ones move there on their own (#61).

## 0.5.119

- Desktop: handing playback over, or syncing a long history, from the phone over weak Wi-Fi no longer fails after 5 seconds: a large transfer gets up to 20 seconds (#60).

## 0.5.118

- Desktop: "Link a phone" (Settings › App › Remote) opens 10 minutes during which a phone can learn how to reach the computer away from home, with a new relay key each time; outside that window the key is no longer handed out on the local network (#62).
- Android: the linked computer's texts say to press "Link a phone" on the computer to also reach it away from home (#62).

## 0.5.117

- One stream per account, as TIDAL's terms require: pressing Play pauses the account's other devices (official apps included), and when another device starts playing, Seaglass pauses and says so (#35).

## 0.5.116

- chore: the player state types the interface receives are now generated from the Rust ones, so the two can no longer drift apart (#44).

## 0.5.115

- Previous while paused now resumes playback, also when it goes back to the start of the track (#47).

## 0.5.114

- Each listen is now reported to TIDAL the way its official apps report theirs (play log), so that it can count for the artists (#34).

## 0.5.113

- When TIDAL answers "too many requests", every request now waits for the same pause (following `Retry-After`) instead of retrying on its own, and new releases of followed artists are read 3 artists at a time (#37).

## 0.5.112

- The sign-in screen and Settings › Application say that Seaglass signs in with the identifier of TIDAL's Android app, not authorized by TIDAL for other apps, with a link to the explanation (#38).

## 0.5.111

- The Jam panel says that a Jam is for private use: TIDAL's terms do not allow public or commercial playback (#39).

## 0.5.110 (published 2026-11-24)

- Desktop: "Copy as image" in the Recap view copies a summary card of the period (listening time, plays, days, new artists and the top 5 tracks) in the active theme's colors (#16).

## 0.5.109

- Desktop: the soundtrack widescreen bars in "Now playing" no longer hide the end of the queue or lyrics: the content fits between them, the bars follow the window's shape and slide out when the soundtrack ends (#11).

## 0.5.108

- chore: "Try it in your browser" on the website, the app's interface and themes with an invented catalog, built from the latest release (#28).

## 0.5.107

- chore: `cookie` 0.18.3 (RUSTSEC-2026-0594, private cookie nonces can repeat after a fork), pulled in by Tauri.

## 0.5.106 (published 2026-11-22)

- The project moved to GitHub: "Source code" and "Report a bug" in Settings › Application now open github.com/BeBanana1/Seaglass.
- chore: `url` 2.5.9 (RUSTSEC-2026-0592, stack overflow on nested `blob:` URLs).

## 0.5.105

- Desktop: "Copy as image" in the Now playing menu: a square card with the cover, title, artists, album and the played format, in the theme's colors, copied to the clipboard (#518).

## 0.5.104

- The "Play" buttons (album, playlist, mix, library, recap, drive mode, remote control) now turn shuffle off and play in order; a track picked in a list keeps the current shuffle mode (#526).

## 0.5.103

- Recap: audio panel with the share of hi-res, lossless and lossy listens, the share and time in bit-perfect, and the formats played most; each listen now records the format it was played in, synced with the linked device (#524).

## 0.5.102

- Recap: plays over the period (by month or by day), a day × hour heatmap, and moments: longest listening streak, most replayed track in a day, first track of the period (#521).

## 0.5.101

- Project website at seaglass.bebanana.ch: home and download pages, linked from Settings › Application; updates now come from seaglass.bebanana.ch/updates (#517)

## 0.5.100

- The home customization page opens again when the same album appears in several sections (#514).

## 0.5.99

- Smoother blind test clip bar and ring: no more small roll-backs, and the playback bar benefits too (#501).

## 0.5.98

- chore: frontend formatted by Prettier (`pnpm format`, checked in CI), `.editorconfig` for the editors

## 0.5.97

- The version log in Settings › Application is now written in English, like the rest of the project's documentation

## 0.5.96 (published 2026-11-18)

- The signal path shows how far the track is in memory ("in memory up to 2:40") instead of the lead over playback, which went up and down in jolts while filling (#498)

## 0.5.95

- A track started from a search in a playlist or the liked tracks plays the whole list from it (shuffled if shuffle is on), not just the results (#496)

## 0.5.94

- Android: Settings › Playback says when the battery is currently lowering the quality (battery saver, low battery), instead of making the setting look ignored (#492)

## 0.5.93

- Android: sound is back in Low quality on Bluetooth headphones; HE-AAC is no longer sent to the audio chip (offload), High quality's AAC still is (#492)

## 0.5.92

- Android: no more micro-dropouts on Bluetooth headphones; the playback thread no longer sleeps between two fills of the audio buffer, except in offload (#491)

## 0.5.91

- chore: project shareable without the author's server: updater public key built in from `SEAGLASS_UPDATER_PUBKEY`, no default address left in the release scripts or the relay (#489)

## 0.5.90 (published 2026-11-18)

- Android: FLAC decoded by the phone's audio chip when it can do it without gaps between tracks (offload), to put less load on the CPU with the screen off; turned off when the equalizer is active (#474)

## 0.5.89

- Android: no more progress bar in the mini player; its animation made the app redraw continuously during playback (#480)

## 0.5.88

- Android: the player puts less load on the CPU during screen-off playback (ExoPlayer dynamic scheduling, #474)

## 0.5.87

- Android: mini player progress bar animated by the compositor, less CPU during foreground playback (#473)

## 0.5.86

- Android: the app no longer starts with the desktop layout when the first call to the backend fails (#472)

## 0.5.85 (published 2026-11-18)

- Notifications for new releases from followed artists, off by default (Settings › Notifications); a click opens the album, or the feed if there are several (#435)

## 0.5.84

- Optional scrobbling to ListenBrainz: token to paste in Settings › Application, listens kept offline and sent later (#431)

## 0.5.83

- Clickable credits: a name opens the list of tracks the person is credited on, with their roles; "Credits" entry on the artist page (#429)

## 0.5.82

- Android: parametric equalizer, same profiles and AutoEQ import as on desktop (#467)

## 0.5.81

- Desktop: parametric equalizer (peaks and shelves, preamp), named profiles, AutoEQ profile import, response curve; remembered per audio output with the per-device settings (#428)

## 0.5.80

- Jam: guests can vote to skip the current track, beyond a number of votes chosen by the host (#433)

## 0.5.79

- Configurable Jam relay (address and key) in Settings › Application, switch to remove the Jam from the app, automatic updates can be turned off; server addresses read at build time (#452)

## 0.5.78

- Jam: guests can read the lyrics of the current track, synced when TIDAL provides them (#448)

## 0.5.77

- The progress bar shows as a light band the part of the track already in memory, and the signal path its lead ("+2:40 in memory", "track in memory", "next ready") (#453)

## 0.5.76

- Jam: the host can let guests set the volume, under a cap they choose (#449)

## 0.5.75

- Android: a handle on the right of queue tracks lets you move them with a finger; a long press on the track still opens its menu (#450)

## 0.5.74

- Blind test: the remaining-time ring waits for the clip to actually play instead of starting during loading then going back to the start (#445)

## 0.5.73

- Blind test: the choices in 4-choice mode show the title on 2 lines instead of cropping it, in the app and on the Jam guest page (#446)

## 0.5.72 (published 2026-11-13)

- chore: build without warnings: Android release that failed on an apksigner warning, dead code on Android, split bundle, non-incremental Kotlin compilation (#443)

## 0.5.71

- Multiplayer blind test: Jam guests answer from their phone, live ranking, bonus for the fastest, the host plays or hosts (#441).

## 0.5.70

- Blind test: from a playlist, a mix, an album, a smart list or the liked tracks, guess the title or artist of 15 s clips, by typing or among 4 choices, with score and streak. The track stays hidden everywhere (lock screen, Discord, notification) until the answer, and the queue comes back at the end (#434).

## 0.5.69

- Playback handoff and listening history away from home too: the phone reaches the computer through the relay, end-to-end encrypted (#430).

## 0.5.68

- Listening history synced between the computer and the linked Android app, on the local network: stats, recap and "Played in Seaglass" count the listens of both (#430).

## 0.5.67

- Sleep timer: pause at the end of the album, the playlist or the queue (#436).

## 0.5.66 (published 2026-11-13)

- Playback handoff between the computer and the Android app: "Resume here" and "Continue on the computer" from the phone, with "Accept handoffs" on the computer (#414).

## 0.5.65

- Windows: the remote and the local network Jam give the local network address, no longer the VPN's when a VPN is active (#425).

## 0.5.64

- Monthly and yearly recap, opened from the stats: listening time, listening days, track and artist of the period, discoveries, favorite listening day and hour, rankings (#417).

## 0.5.63

- Feed completed with recent releases from followed artists that TIDAL leaves out, with a counter of unseen new items in the navigation (#415).

## 0.5.62

- Desktop: settings specific to each audio output, off by default (Settings › Playback › Audio output): volume, normalization and exclusive mode remembered per device and restored when it becomes the output again, including behind the default output (#416).

## 0.5.61

- Desktop: global keyboard shortcuts, off by default (play/pause, next, previous, volume, like the track, show the window), combinations editable in Settings › Application; a combination taken by another app is reported (#413).

## 0.5.60

- Desktop: command palette (Ctrl+K) to go to a page, run an action (playback, sleep timer, exclusive mode, theme, window…) or search for a track, album, artist or playlist; `/` still opens the Search page (#412).

## 0.5.59

- Windows: full screen (F11) no longer lags on hover after a few seconds (#191).

## 0.5.58

- Import a Deezer, Spotify or Apple Music playlist by pasting its link: preview of the tracks found on TIDAL, to check or not found, then playback or creation of a playlist (#328).

## 0.5.57

- Playlist folders: shown in Library › Playlists and in "Add to a playlist", created, renamed and deleted from the app, "Move to a folder…" in a playlist's menu; nothing changes without folders (#331).

## 0.5.56

- Multiple track selection: Ctrl+click, Shift+click and Ctrl+A on desktop, "Select" on long press on Android, then play next, add to the queue or to a playlist, like or remove from the playlist in one go (#332).

## 0.5.55

- Desktop: library export (liked tracks, albums, artists, playlists) as JSON and CSV in Documents › Seaglass, from Settings › Application (#330).

## 0.5.54

- Easter eggs, last details: a hidden track in the queue on February 29, a dial sleep timer on October 21, a station clock progress bar on August 1, and a search that counts in parsecs (#399).

## 0.5.53

- Easter eggs, the end: "Now playing" in widescreen on a selection of film soundtracks, a "The End" card when the queue ends with the Showing theme, and unsettlingly polite refusals with the Ship Computer theme (#399).

## 0.5.52

- Easter eggs, continued: volume at 11, ∞ on repeat after ten listens of the same track, end credits hidden in Settings › Application, big-pixel covers from the keyboard, a track not found in an empty playlist, a one-hour sleep timer, and two details specific to the Cyberpunk and Desert themes (#399).

## 0.5.51

- Easter eggs: small details in the header on certain days and brief effects for a few searches, without sound. Can be turned off in Settings › Appearance (#399).

## 0.5.50 (published 2026-11-12)

- New Title Sequence theme: the cut paper of 50s-60s title sequences, orange, red and cream flats on black paper, panels cut with scissors, crooked titles as stuck-on labels. The progress bar is a broken line and loading a spiral (#339).

## 0.5.49

- New Desert theme: sand space opera, ochres, sand and pale sky, low horizon, thin and widely spaced titles, geometric glyphs in front of the navigation and a deep blue reserved for the play button. Progress leaves a trail in the sand, loading is a dune ripple and, on desktop, a tiny worm crosses the horizon once at the end of an album (#339).

## 0.5.48

- New Grand Hotel theme: pastel and symmetrical comedy, powder pink, burgundy and mustard, striped wallpaper, double-ruled frames, cartouche labels and track numbers as medallions. Home sections are numbered as chapters, the queue is titled "Programme", a concierge key accompanies the settings and "Now playing" is centered (#339).

## 0.5.47

- New Film Noir theme: strict black and white, slanted venetian blind shadows, 40s poster titles and typewriter information; only the covers stay in color. Notifications arrive as telegrams, still smoke rises in "Now playing" and the empty search has its tired detective (#339).

## 0.5.46

- New Ship Computer theme: the spaceship screens of 70s-80s science fiction, amber on near-black, numbered labels, color blocks and warning stripes. The "Now playing" signal path becomes a systems diagram with indicator lights, a fixed red light watches near the play button and startup runs a self-test sequence (#339).

## 0.5.45

- New Showing theme: the movie theater, theater black, red velvet curtains, titles in credit capitals. "Now playing" switches to widescreen with the title as an intertitle; a reel change cue appears on the cover in the last 30 seconds, loading is a leader countdown and the signal path a projection technical sheet (#339).

## 0.5.44

- New Cassette theme: 70s hi-fi, walnut, burnt orange, J-card stripes. The progress bar is a tape going from one reel to the other, and the "Now playing" signal path shows as needle VU meters (#338).

## 0.5.43

- New Art Deco theme: night blue, gold rules, fans in the corners, geometric capital titles, buttons as cut-corner cartouches; in "Now playing", the cover is framed like a poster (#338).

## 0.5.42

- New Estampe theme: Japanese woodblock print on washi paper, indigo ink, serif titles, double frames, flat waves and sun, vermilion seal (#338).

## 0.5.41

- New Midnight theme: pure black, thin rules, no decoration, the cover is the only color. On an OLED screen (like most phones'), black turns the pixels off (#338).

## 0.5.40

- Appearance page reorganized: the current theme at the top, with its light or dark variant and its accent color, then a compact gallery last, filterable (all, favorites, light, dark). A star makes a theme a favorite, at the top of the gallery (#390).

## 0.5.39

- Desktop: remote control. Drive the computer's playback from your phone's browser, on the same Wi-Fi: play / pause, previous and next tracks, position, volume, shuffle, repeat, queue, search, albums and playlists. Turn it on in Settings › Application; the QR code is scanned once, "New code" disconnects the phones (#336).

## 0.5.38

- Smart playlists computed on this device: "My top 50 this month", "On repeat", "Forgotten favorites" and "Liked, never played". They open from the stats, can be pinned and added to a playlist (#383).

## 0.5.37

- Clean up one of your playlists or your liked tracks: duplicates (same track, or same song in another edition) and tracks removed from the catalog, with the same song in an available version to replace them; check what to keep, apply, and "Undo" stays possible (#382).

## 0.5.36

- Desktop: mini player, a small window with the cover, the title, Previous, Play / Pause, Next and the heart, optionally always on top, which replaces the large window until you go back to it; opened by the playback bar button, Ctrl+M or the notification area, and reopened at the same place (#384).

## 0.5.35 (published 2026-11-12)

- Block a track or an artist from a track's menu or "Now playing": it is no longer offered by mixes or radios, on all devices; list and "Unblock" in Settings › Playback (#334).

## 0.5.34

- Settings backup (Settings › Application): copy your interface and playback settings as text, then paste them into Seaglass on another device; what does not apply to the device is ignored and reported (#352).

## 0.5.33

- Listening stats (Library › Stats): most played tracks, albums and artists and listening time over 7 days, 30 days, 12 months or the whole history, computed on the device; the history now keeps 50,000 listens (#326).

## 0.5.32

- Album page: "Other versions" (deluxe, remaster, anniversary…) and "More by <artist>" rows at the bottom of the page (#350).

## 0.5.31

- Windows: Previous, Play / Pause and Next buttons under the window's thumbnail in the taskbar, grayed out when the action is not possible and adapted to the light or dark theme (#333).

## 0.5.30

- Android: one quality on Wi-Fi and another on mobile data, and a setting that lowers the quality when the battery is low (High under 50 %, Low under 20 % or with battery saver, nothing while charging) (#365).

## 0.5.29

- AI-generated music: "AI" badge on tracks and albums the service tags as such, and a "Hide AI-generated music" setting, on by default, with the same scope as the explicit filter (#369).

## 0.5.28

- "Hide explicit content" setting (Settings › Playback): explicit tracks and albums disappear from search, pages, home, mixes, radios and the Jam; your favorites and playlists stay complete. "E" badge on albums (#368).

## 0.5.27

- Android: two more qualities in Settings › Playback, Low (AAC 96 kbit/s) and Max (FLAC up to 24-bit / 192 kHz, with the hi-res edition as on desktop) (#366).

## 0.5.26

- Android: the home screen widget and the app icon's pin shortcuts, announced in 0.5.24 and 0.5.25, were missing from the published app (it had been built with an old copy of its Android code); they are there now (#370).

## 0.5.25 (published 2026-11-11)

- Android: home screen widget with the cover, title, artist and the Previous, Play / Pause and Next buttons; tapping the cover opens "Now playing" (#329).

## 0.5.24

- Android: a long press on the app icon offers the first four pins; a tap starts their playback, and each can be placed as an icon on the home screen. Link `seaglass://pin/<key>` for Modes and Routines (#335).

## 0.5.23

- chore: no more "method `factor` is never used" warning when building the Android app (#357).

## 0.5.22

- Android: "Quality" setting in Settings › Playback: Lossless (as before) or High (AAC 320 kbit/s), which needs about three times less data for the same sound over Bluetooth (#325).

## 0.5.21

- Android: with the screen off or the app in the background, the interface no longer recomputes the playback position several times per second for nothing (#324).

## 0.5.20

- Android: music loads in large bursts (up to 5 minutes ahead) instead of a continuous trickle, to let Wi-Fi and the mobile network rest in between and save battery (#323).

## 0.5.19

- "Undo" button after removing a track from a playlist: it goes back to its position (#349).

## 0.5.18 (published 2026-11-11)

- "Undo" button for a few seconds after clearing the queue, removing a track from the queue, removing a favorite or removing an item from "Save for later" (#349).

## 0.5.17

- Interface animations configurable in Settings › Appearance: follow the system, reduced or full (#351).

## 0.5.16

- Desktop: playback pauses when the headphones or the audio output in use are unplugged, instead of continuing on the speakers (configurable in Settings › Playback › Audio output) (#348).
- Desktop: "Resume playback at launch" option (Settings › Playback › Startup), never at sign-in or after a crash (#353).

## 0.5.15

- Android: earbuds resume playback after a pause of more than a minute, app in the background (the notification stays shown 10 minutes after a pause) (#247).

## 0.5.14

- Android: the "Now playing" queue scrolls again (#342).

## 0.5.13

- Save the queue as a playlist (new or existing), current track included, in play order (#327).

## 0.5.12

- Version log in Settings › Application, limited to the platform's changes (#340).

## 0.5.11

- Interface size configurable on desktop (80 to 150 %) in Settings › Appearance, with Ctrl + "+", Ctrl + "-" and Ctrl + 0 (#337).

## 0.5.10

- Logs and crash reports kept locally (desktop and Android): `seaglass.log`, Rust panics, Kotlin exceptions and abnormal exits reported by Android; Settings › Application › Logs to copy the log or the last report, and a toast at the launch following a crash (#192).

## 0.5.9

- Linux: mpv, launched from the AppImage, no longer receives its library and plugin paths (it loaded 95 libraries from the AppImage instead of the system's) (#320).

## 0.5.8

- Linux: automatic updates of the AppImage (signed, announced in the same `latest.json` as Windows), relaunch after installation; disabled outside an AppImage, clear message if its folder is not writable (#314).

## 0.5.7

- Player: `loadfile` sent with named arguments, which Ubuntu 24.04's mpv 0.37 also understands; it refused any resume at a position and volume normalization (#316).

## 0.5.6

- Linux: system media controls through MPRIS (media keys, desktop applet, `playerctl`, KDE Connect): title, artist, album, cover, position, play/pause, next, previous, seek, shuffle, repeat and volume (#312).

## 0.5.5

- Linux: PipeWire, PulseAudio or ALSA audio output depending on what is available, mpv stopped with the app even on a crash, exclusive mode hidden outside Windows; AppImage with bundled GStreamer (without it, the sign-in bot check does not show), session kept in the Secret Service (GNOME Keyring, KWallet); sign-in in the system browser, TIDAL blocking Linux's built-in browser; tested in WSL (#17).

## 0.5.4

- Exclusive mode: no more crackles or repeated bits on USB interfaces that wake the player less often than their announced period (Focusrite); 50 ms exclusive buffer (#308).

## 0.5.3

- Android: no more "unused import" warning on `flush_blocking` when building, the re-export now only exists on desktop like its only caller (#307).

## 0.5.2 (published 2026-11-10)

- Android: in driving mode, a tile plays its playlist or liked tracks in the order of their page (chosen sort included), and the › band on the right of each tile opens its page (#193).

## 0.5.1

- Android: when moving a home section with a finger, the page no longer scrolls down endlessly; the row stays in the list and scrolling stops at its end (#302).

## 0.5.0

- Windows: WASAPI exclusive mode (Settings › Playback): output opened for Seaglass alone, live toggle, normalization suspended, opening failure reported without falling back to shared mode; the signal path reads the format actually sent to the device and only announces "Bit-perfect" in exclusive mode. End of phase 5 (#245).

## 0.4.119

- Android: Back closes driving mode opened by the shortcut or the link instead of quitting the app; Back is now asked directly of the interface (#193).

## 0.4.118

- Android: full-screen driving mode (large playback buttons, 1 to 8 tiles that start a playlist, a mix, the liked tracks or "Save for later" in one tap), opened by the car icon, the app shortcut or the `seaglass://drive` link; mixes can also be pinned in the desktop sidebar (#193).

## 0.4.117

- Android: repeat and shuffle requested by a controller (car stereo, watch) go back to Rust, and the media session no longer offers to change ExoPlayer's playlist, speed or volume (#254).

## 0.4.116

- Jam: limits counted per guest (cap 5 times wider per address), failed code attempts forgotten after a quarter hour, 100 Jam tracks pending at most, code remembered per Jam in the page; relay to redeploy (#256).

## 0.4.115

- Frontend tests with `vitest` (list sort and filter, formats, signal path, links, reordering, swipe), run by CI; nothing changes in the app (#264).

## 0.4.114

- Android: the current track is highlighted as soon as it starts, no longer only after a pause (#291).

## 0.4.113

- Customized home: drag and drop of sections works again on Windows (the queue and playlists too), and on Android a section moves with a long press then dragging the finger (#290).

## 0.4.112 (published 2026-11-10)

- Jam: host controls (collapsed): per-guest limit on pending tracks, albums allowed or not, additions paused, guests kicked or readmitted; a track already in the queue is refused (#288).

## 0.4.111

- Frozen mpv: stopped after 5 s without an answer instead of blocking the player; stopped or crashed mpv: restarted once and the track resumes (#255).

## 0.4.110

- "Now playing" shows the hi-res edition actually played, with its format, and opens its album (#111).

## 0.4.109

- Session: a transient TIDAL outage no longer erases the refresh token, a session not resumed at launch is retried on its own, and a session refused midway goes back to the sign-in screen (#252, #259).

## 0.4.108

- Android: Back only quits the app from the home page, and "Now playing" opened from the notification goes back to the page the track plays from (#240).

## 0.4.107

- Current track more visible in lists: tinted background, accent bar and equalizer (#241).

## 0.4.106

- Home sections can be reordered by drag and drop in "Customize" (#246).

## 0.4.105

- Search runs as you type, the history only keeps the kept query (#248).

## 0.4.104

- Accent color kept for each theme (#250).

## 0.4.103

- "Save for later" can be pinned in the sidebar (#244).

## 0.4.102

- "Save for later": bookmark next to the heart to remove a track in one click (#249).

## 0.4.101

- Sign-in in private browsing, browsing data cleared on sign-out (#258).

## 0.4.100

- Android: toasts above the open keyboard (#251).

## 0.4.99

- Android: lyrics (and queue) panel centered in full screen (#242).

## 0.4.98

- Android: display locked in portrait (#243).

## 0.4.97

- Small defects from the audit: guest page fragment, HTTPS-only HTTP clients, "feat." cut, `FileProvider` paths (#262).

## 0.4.96

- Last save of the queue, position and volume on shutdown and before an update (#260).

## 0.4.95

- mpv from `PATH` used only in debug; "mpv not found" banner if the bundled mpv is missing (#261).

## 0.4.94 (published 2026-11-06)

- Buttons with music app logos on the Jam guest page (#225).

## 0.4.93 (published 2026-11-06)

- Android: tapped `https://tidal.com/…` links opened in the app on Android, to turn on in Settings (#203).

## 0.4.92 (published 2026-11-06)

- Discord presence, "Listening to Seaglass" (#215).

## 0.4.91

- Spotify, Deezer, Apple Music, YouTube Music or TIDAL link pasted into the Jam search (#229), links to these apps on the guest page (#225).

## 0.4.90

- Search tracks whose name matches the query come before those of artists with that name, in the app and the Jam (#232).

## 0.4.89

- Clicking the notification area icon hides the window already in front (#226), "Save for later" button in an album's header (#227).

## 0.4.88

- Albums in the Jam, and removal of their own additions by a guest (#223).

## 0.4.87

- Play / pause by Jam guests, at the host's choice (#222).

## 0.4.86

- Cross to clear the Jam search (#224).

## 0.4.85 (published 2026-11-06)

- Quick access to the Jam from "Now playing", relay resume delay raised to 30 min (#25).

## 0.4.84

- Android: Jam from Android, online only (#25, step 4, being verified on the S21).

## 0.4.83

- Online Jam through the relay, without shared Wi-Fi (#25, step 3b), local network as second choice.

## 0.4.82

- Jam relay (#25, step 3a, `relay/`, to deploy), guest page with relative paths.

## 0.4.81

- Local Jam, step 2 (#25): QR code, guest's first name in the queue, state pushed live to guests.

## 0.4.80

- "Save for later" (TIDAL's Save for later), library tab and menu entry (#196).

## 0.4.79

- Local Jam, step 1 (#25): guests on the same network add tracks to the queue from a web page.

## 0.4.78 (published 2026-11-05)

- Manage your playlists, reorder, rename, delete (#201), local listening history and "Played in Seaglass" (#202), shared link to the app on Android (#203, to verify on the S21), mixes in the library (#204), full artist page (#205).

## 0.4.77

- Full home page, next pages of the feed (#207).

## 0.4.76

- Search history (#211).

## 0.4.75

- Pasted TIDAL link opened in the app, on desktop (#203), credits of a whole album (#206).

## 0.4.74

- Android: page headers centered on Android, Play / Shuffle then the other buttons on two rows, full-width filter and sort in one button (#182).

## 0.4.73

- Android: app name aligned with the header buttons, centered with the version below on Android (#183).

## 0.4.72

- Playlists and library tabs kept from one launch to the next, long lists shown in chunks (#181).

## 0.4.71

- Rotating "Featured" banner, which can be hidden and skipped (#185), link to the repository and issues in About (#188), desktop update check without waiting for the download (#187), installer images (#194).

## 0.4.70 (published 2026-11-05)

- Track Radio button in "Now playing" (#179), artists not clickable in rows on Android (#180), "Featured" banner without "Open album" and lower on Android (#184), system language read from `java.util.Locale` on Android (#186), "Sign out" under About in `--danger`, no longer in the desktop header (#189), compact "Now playing" on Android, without a label (#195).

## 0.4.69 (published 2026-11-04)

- Android: swiping a track to the right adds it to the queue on Android (#174).

## 0.4.68

- Android: lyrics and queue in full screen in "Now playing" on Android (#173).

## 0.4.67

- Light and dark Alloy themes (#175).

## 0.4.66 (published 2026-11-04)

- Clickable queue tracks, playback from the queue (#167).

## 0.4.65

- No more "no available activity" crash when controlling playback after swiping the app away, player commands through direct JNI (#169).

## 0.4.64

- "Previous" no longer fills the manual queue with tracks the user never put there (#166).

## 0.4.63

- Android: clickable Android notification (opens "Now playing") with shuffle and repeat buttons (#163).

## 0.4.62

- Play / Shuffle in liked tracks (#161), no more numbers in playlists and mixes on Android (#162).

## 0.4.61

- Android: no animated background or decoration on Android (#158).

## 0.4.60

- The APK carries the version from `VERSION` instead of 1.0 (#157).

## 0.4.59

- Playlists reopened without "Loading…", revalidated through ETag (#152).

## 0.4.58 (published 2026-11-04)

- Android: search mode in a playlist and the liked tracks on Android (#151).

## 0.4.57

- Security and performance audit, mostly Android (#144 to #148, see "Audit (0.4.57)").

## 0.4.56

- Short-lived messages centered above playback, on a solid surface, visible in "Now playing" (#150).

## 0.4.55

- Android: "Liked tracks" tab in Android's navigation, settings at the top right (#143).

## 0.4.54 (published 2026-11-03)

- Windows: the installer makes Windows reread the icon (#139).

## 0.4.53

- Faster release builds (ThinLTO, no more `staticlib`), Android build warnings handled.

## 0.4.52 (published 2026-11-03)

- New logo, vinyl with sun and sea, on Android too (#126).

## 0.4.51

- Real full screen (F11) (#131).

## 0.4.49

- "Playing from" in "Now playing" (#124).

## 0.4.48

- Lyrics and queue side by side in "Now playing" (#119).

## 0.4.47 (published 2026-11-03)

- Android: signed release APK and updates on Android (#24).

## 0.4.46

- Android: touch layout on Android (#24).

## 0.4.45

- Android: refresh token in the Android Keystore (#24).

## 0.4.44

- Android: Media3 playback and media session on Android (#24).

## 0.4.43 (published 2026-11-03)

- Android: Android skeleton, without playback, with sign-in (#24).

## 0.4.42

- Abstract playback engine, first step of the Android app (#24).

## 0.4.41 (published 2026-11-03)

- (no note in the old status)

## 0.4.40

- feat(integrations): notification area icon and close to tray (#83)

## 0.4.37

- feat(library): sort remembered per playlist and for liked tracks (#93)

## 0.4.36

- perf(ui): list thumbnails at 160 px (#89)

## 0.4.35

- Aero theme (#101).

## 0.4.30

- chore: version 0.4.30 (#91)

## 0.4.29

- chore: version 0.4.29 (#90)

## 0.4.28

- chore: version 0.4.28 (#78)

## 0.4.27

- chore: version 0.4.27 (#80)

## 0.4.26

- chore: version 0.4.26 (#92)

## 0.4.25

- feat(player): clear message when the CPU lacks the AVX2 required by mpv (#92)
- feat(player): choice of the audio output device (#79)
- feat(library): album, artist and playlist favorites (#81)
- feat(player): sleep timer (#85)
- perf(ui): long lists without recomputing on every position (#88)
- feat(info): track credits in Track info (#84)
- feat(player): volume normalization through ReplayGain (#82)

## 0.4.24 (published 2026-10-30)

- Bauhaus theme (#70).

## 0.4.23

- Risograph theme (#69).

## 0.4.22

- Terminal theme (#68).

## 0.4.21

- Light and dark Neumorphism themes (#67).

## 0.4.20

- Cyberpunk theme (#66).

## 0.4.19

- Solarpunk theme (#65).

## 0.4.18

- Theme tokens, prerequisite of the #62 theme batch (#64).

## 0.4.17

- Interface in English (#7).

## 0.4.16

- Mix and radio images (#56).

## 0.4.15 (published 2026-10-30)

- Hi-res edition in "Ask" mode and link to the hi-res album (#59).

## 0.4.14 (published 2026-10-30)

- Track info and bitrate in the signal path (#3).

## 0.4.13

- Hi-res edition also found on a twin album with different ISRCs (#55).

## 0.4.12 (published 2026-10-30)

- Liked tracks and adding to playlists (#4).

## 0.4.11

- Track context menu (#52).

## 0.4.10 (published 2026-10-30)

- Hi-res edition shown clearly in the signal path (#18).

## 0.4.9

- Monthly mixes in the feed (#14).

## 0.4.8

- Mixes and radios (#11), feed (#14), synced lyrics (#5), hi-res edition of a track that has none (#18).

## 0.4.7 (published 2026-10-30)

- Installer in French, download page at `https://updates.bebanana.ch/seaglass/`.

## 0.4.6 (published 2026-10-30)

- Pinned playlists (#10), accent color (#23), clear the queue (#41), "Check for updates" button (#43).

## 0.4.5 (published 2026-10-30)

- Settings page (#9), volume (#29), mpv cache, launch at startup (#13), customizable home (#21, #22), list filter and sort (#1, #2), adding albums to the queue (#15), queue in "Now playing" (#20).

## 0.4.4 (published 2026-10-29)

- Windows: first published version: signed NSIS installer, bundled mpv, automatic updates.

## 0.4.3

- chore: release v0.4.3 (fixes #6, #8, #12, #27)

## 0.4.2

- chore: Gitea issues access for Claude sessions via gitea-mcp (v0.4.2)

## 0.4.1

- feat(ui): Acidwave and Surreal themes (v0.4.1)

## 0.4.0

- feat(ui): three themes, now-playing view and signal path (v0.4.0)

## 0.3.1

- Windows: feat(integrations): Windows media controls via SMTC (v0.3.1)

## 0.3.0

- feat(views): home, search, album, artist, playlist and library (v0.3.0)

## 0.2.0

- feat(player): queue, gapless playback and persistence (v0.2.0)
