# Flash: sync with no network

Flash moves your library from the phone's screen to the computer's camera. No Wi-Fi, no internet, no
cable: use it on a plane, on a network that blocks everything, or with a computer you keep offline.
When both are online, Link does the same thing by itself.

<p align="center">
  <img src="media/phone-color-flash.gif" width="26%" alt="The Zone iPhone app showing color Flash codes with a retro wave sweep between them">
  &nbsp;
  <img src="media/flash-page.gif" width="70%" alt="The zone Flash page: the camera reads the codes and a mosaic of the library fills in">
</p>

## Use it

1. Run `zone open --flash`, or choose **Flash** at the top of the page, and allow the camera. In Zone
   for Mac, choose **Flash** in the menu.
2. On the iPhone, open **Settings > Computers > your computer > Send by Flash**. Turn the brightness up
   and hold the screen about a hand's width from the camera, so the code fills most of the square.
3. Watch your library assemble, one tile per piece. When the page says **Done** with the item count,
   tap **Done** on the phone.

The phone has to be [paired](iphone.md#pair) with the computer, because the codes are encrypted with a
key both sides get at pairing. Pairing needs no network either: scan the code from `zone pair` while
offline, and the first flash completes it.

## Get a good read

- **Any code helps, in any order.** If the camera misses some, the phone keeps going until the computer
  has enough. The page shows how many pieces are left and which codes it missed.
- **If nothing reads,** turn the brightness up, move closer, tilt away from glare and keep the phone
  steady. The page suggests the same when it sees no code for a few seconds.
- **With an older camera,** turn on **Black and white codes (for older cameras)** on the phone's Flash
  screen. Color carries three codes in every picture, so it moves three times as much.
- **If you stop early,** nothing is stored. Start again whenever you like.
- **If the page says the flash cannot be opened,** pair the phone with this computer first.

## Send one meeting recording

After a network sync with Zone 1.0.11 or later, turn on **Send meeting recordings** for the computer and
choose **Send one meeting recording instead** in Flash. Check the title. Confirm each part only when the
page says **Part saved** or **Recording saved** for the same flash.

## How it works

- **The code.** Each picture is one QR code, or three at once in the red, green and blue light. The page
  works out the palette from each picture and undoes the way a camera blurs the colors together.
- **The checks.** A code misread as another valid code is found by the others, which have to agree with
  it, and set aside. When a flash is complete, zone reads every item back from the library and compares
  the count, times and text with what the phone said it sent.
- **The name.** Each flash has one, such as `8f3a 21c4`, shown on both screens so you can tell they mean
  the same flash. A flash is stored once: showing it again changes nothing.
- **The size.** One flash carries up to 4,096 pieces. A larger library goes as several, one after another.
- **The speed.** The phone chooses how much each code carries and how many it shows a second. At 900
  bytes a code and 20 codes a second that is about 18 kilobytes of compressed data a second in black and
  white. zone reads a picture in about 2.5 milliseconds, or about 17 in color.
- **The limit.** If the codes never come together, zone stops after about twelve loops of the phone's
  codes and says so. Choose **Start over** with the phone steady and close.
- **The privacy.** The pictures go from the browser to zone on the same computer and are thrown away once
  read. Someone filming the screen gets nothing they can open.

The wire format is in [PROTOCOL.md](../PROTOCOL.md#carrier-2-flash). To test Flash without a phone or a
camera, see [development.md](development.md#test).
