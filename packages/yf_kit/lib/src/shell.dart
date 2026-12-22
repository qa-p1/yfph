import 'package:material_ui/material_ui.dart';

import 'buttons.dart';
import 'icons.dart';
import 'palette.dart';
import 'press.dart';
import 'tokens.dart';
import 'type.dart';
import 'wordmark.dart';

/// A page: a title bar and a scrolling column of blocks, centred on wide
/// screens. Pages inside [YfShell] set [back] to false.
class YfPage extends StatelessWidget {
  const YfPage({
    super.key,
    this.title,
    this.actions = const [],
    this.back = true,
    this.maxWidth = YfSize.pageMax,
    this.bottom,
    required this.children,
  });

  /// Null hides the bar: the page opens with its own headline.
  final String? title;
  final List<Widget> actions;
  final bool back;
  final double maxWidth;

  /// Stays at the bottom while the rest scrolls: the primary button.
  final Widget? bottom;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    Widget centred(Widget child) => Center(
      heightFactor: 1,
      child: ConstrainedBox(
        constraints: BoxConstraints(maxWidth: maxWidth),
        child: child,
      ),
    );
    return Scaffold(
      body: SafeArea(
        child: Column(
          children: [
            Expanded(
              child: SingleChildScrollView(
                padding: const EdgeInsets.fromLTRB(20, 14, 20, 28),
                child: centred(
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    spacing: YfSpace.blocks,
                    children: [
                      if (title != null) YfTopBar(title: title!, back: back, actions: actions),
                      ...children,
                    ],
                  ),
                ),
              ),
            ),
            if (bottom != null)
              Padding(padding: const EdgeInsets.fromLTRB(20, 8, 20, 20), child: centred(bottom!)),
          ],
        ),
      ),
    );
  }
}

/// Back, title, actions.
class YfTopBar extends StatelessWidget {
  const YfTopBar({super.key, required this.title, this.back = true, this.actions = const []});

  final String title;
  final bool back;
  final List<Widget> actions;

  @override
  Widget build(BuildContext context) {
    final canGoBack = back && Navigator.of(context).canPop();
    return ConstrainedBox(
      constraints: const BoxConstraints(minHeight: YfSize.minTap),
      child: Row(
        children: [
          if (canGoBack)
            Transform.translate(
              offset: const Offset(-10, 0),
              child: YfIconButton(
                icon: Ph.arrowLeft,
                label: 'Back',
                onTap: () => Navigator.of(context).maybePop(),
              ),
            ),
          Expanded(
            child: Semantics(
              header: true,
              child: Text(
                title,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: (canGoBack ? YfType.title : YfType.headline).copyWith(color: context.yf.ink),
              ),
            ),
          ),
          ...actions.expand((a) => [const SizedBox(width: YfSpace.s), a]),
        ],
      ),
    );
  }
}

@immutable
class YfNavItem {
  const YfNavItem(this.icon, this.label);
  final IconData icon;
  final String label;
}

/// The desktop frame: a sidebar on the left, the page on the right. Below
/// [YfSize.wide] it shows only [child] and the app brings its own phone
/// navigation.
class YfShell extends StatelessWidget {
  const YfShell({
    super.key,
    required this.name,
    required this.items,
    required this.index,
    required this.onSelect,
    required this.child,
    this.footer,
    this.live = false,
  });

  final String name;
  final List<YfNavItem> items;
  final int index;
  final ValueChanged<int> onSelect;
  final Widget child;
  final Widget? footer;

  /// Makes the dot of the name breathe.
  final bool live;

  @override
  Widget build(BuildContext context) {
    if (!context.yfWide) return child;
    final p = context.yf;
    return ColoredBox(
      color: p.bg,
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SafeArea(
            right: false,
            child: Padding(
              padding: const EdgeInsets.fromLTRB(26, 24, 6, 24),
              child: SizedBox(
                width: YfSize.sidebar,
                child: LayoutBuilder(
                  builder: (context, box) => SingleChildScrollView(
                    child: ConstrainedBox(
                      constraints: BoxConstraints(minHeight: box.maxHeight),
                      child: IntrinsicHeight(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            Padding(
                              padding: const EdgeInsets.fromLTRB(14, 4, 14, 18),
                              child: YfWordmark(name, live: live),
                            ),
                            for (var i = 0; i < items.length; i++)
                              Padding(
                                padding: const EdgeInsets.only(bottom: 4),
                                child: _NavButton(
                                  item: items[i],
                                  selected: i == index,
                                  onTap: () => onSelect(i),
                                ),
                              ),
                            const Spacer(),
                            if (footer != null) ...[const SizedBox(height: 20), footer!],
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
          Expanded(child: child),
        ],
      ),
    );
  }
}

class _NavButton extends StatelessWidget {
  const _NavButton({required this.item, required this.selected, required this.onTap});

  final YfNavItem item;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final fg = selected ? p.onAccent : p.ink;
    return YfPress(
      onTap: onTap,
      radius: 15,
      selected: selected,
      color: selected ? p.accent : null,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12),
        child: Row(
          spacing: YfSpace.m,
          children: [
            Icon(item.icon, size: 21, color: fg),
            Expanded(
              child: Text(item.label, style: YfType.strong.copyWith(color: fg)),
            ),
          ],
        ),
      ),
    );
  }
}

/// Opens a sheet: from the bottom on phones, a centred card on wide screens.
Future<T?> showYfSheet<T>(BuildContext context, {required WidgetBuilder builder}) {
  final p = context.yf;
  Widget body(BuildContext context) => Padding(
    padding: EdgeInsets.fromLTRB(20, 20, 20, 24 + MediaQuery.viewInsetsOf(context).bottom),
    child: SingleChildScrollView(child: builder(context)),
  );
  if (context.yfWide) {
    return showDialog<T>(
      context: context,
      builder: (context) => Dialog(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 480),
          child: body(context),
        ),
      ),
    );
  }
  return showModalBottomSheet<T>(
    context: context,
    isScrollControlled: true,
    useSafeArea: true,
    backgroundColor: p.surface,
    builder: body,
  );
}

/// A short message at the bottom, replacing the one before it.
void showYfToast(BuildContext context, String text, {String? action, VoidCallback? onAction}) {
  ScaffoldMessenger.of(context)
    ..clearSnackBars()
    ..showSnackBar(
      SnackBar(
        content: Text(text),
        duration: Duration(seconds: action == null ? 2 : 5),
        action: action == null ? null : SnackBarAction(label: action, onPressed: onAction ?? () {}),
      ),
    );
}
