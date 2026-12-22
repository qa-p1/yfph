import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// Every component of the kit on one page, for eyes and for tests.
class Gallery extends StatelessWidget {
  const Gallery({super.key, required this.name});
  final String name;

  @override
  Widget build(BuildContext context) => YfPage(
    maxWidth: 420,
    children: [
      Row(
        children: [
          YfWordmark(name),
          const Spacer(),
          YfIconButton(icon: Ph.gearSix, label: 'Settings', onTap: () {}),
          YfIconButton(icon: PhBold.plus, label: 'Add', onTap: () {}, filled: true),
        ],
      ),
      Text('Drop a link. Take it with you.', style: YfType.display.copyWith(color: context.yf.ink)),
      YfPrimaryButton(label: 'Start second screen', trailing: 'Wi-Fi 6', onTap: () {}),
      Row(
        spacing: 10,
        children: [
          Expanded(
            child: YfQuietButton(
              label: 'Meeting',
              icon: Ph.videoCamera,
              onPage: true,
              onTap: () {},
            ),
          ),
          Expanded(
            child: YfQuietButton(label: 'Stop all', icon: Ph.stop, danger: true, onTap: () {}),
          ),
        ],
      ),
      YfSegmented(
        values: const [0, 1, 2],
        labels: const ['Touchpad', 'Air mouse', 'Laser'],
        value: 0,
        onChanged: (_) {},
      ),
      YfChips<int>(
        choices: const [
          YfChoice(0, 'Pet', icon: Ph.pawPrint),
          YfChoice(1, 'Baby', icon: Ph.baby),
          YfChoice(2, 'Home', icon: Ph.house),
        ],
        value: 0,
        onChanged: (_) {},
      ),
      YfCard(
        progress: 0.62,
        child: YfRow(
          icon: Ph.filmStrip,
          title: 'Evening mix',
          detail: '128 of 212 MB',
          trailing: Text('62%', style: YfType.number.copyWith(color: context.yf.ink)),
        ),
      ),
      const YfSection('Alert me about', note: 'Desk PC'),
      YfCard.rows([
        YfRow(icon: Ph.monitor, title: 'Desk PC', detail: 'Windows, same Wi-Fi', onTap: () {}),
        YfSwitchRow(
          icon: Ph.personSimpleWalk,
          title: 'Movement',
          detail: 'Only inside the area you draw',
          value: true,
          onChanged: (_) {},
        ),
        YfSwitchRow(
          icon: Ph.speakerHigh,
          title: 'Crying or barking',
          value: false,
          onChanged: (_) {},
        ),
        YfSliderRow(label: 'Brightness', icon: Ph.sun, value: 54, onChanged: (_) {}),
      ]),
      Wrap(
        spacing: 8,
        runSpacing: 8,
        crossAxisAlignment: WrapCrossAlignment.center,
        children: const [
          YfLive('On in Zoom'),
          YfPill('28 ms', accent: true),
          YfPill('Android only'),
          YfPill('1080p', onPicture: true),
        ],
      ),
      YfMeter(levels: [for (var i = 0; i < 48; i++) (i * 37 % 100) / 100]),
      GridView.count(
        crossAxisCount: 3,
        shrinkWrap: true,
        mainAxisSpacing: 10,
        crossAxisSpacing: 10,
        physics: const NeverScrollableScrollPhysics(),
        children: [
          for (final s in YfSwatch.values)
            YfTile(
              label: s.name,
              icon: Ph.musicNotes,
              color: s.color,
              onColor: s.on,
              corner: s == YfSwatch.brick ? '2:14' : null,
              progress: s == YfSwatch.apricot ? 0.5 : null,
              onTap: () {},
            ),
        ],
      ),
    ],
  );
}
