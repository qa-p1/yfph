import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/failure_card.dart';
import 'package:yfph/ui/kept.dart';

/// What is wrong with a role, with the button that repairs it. A one-time setup runs on the
/// computer, so a phone asks the computer to show it.
class SetupCard extends ConsumerWidget {
  const SetupCard({super.key, required this.failure, required this.setup});

  final AppFailure failure;
  final String setup;

  @override
  Widget build(BuildContext context, WidgetRef ref) => FailureCard(
    failure: failure,
    onFix: switch (failure.code) {
      FailureCode.needsSetup => () => tryIt(context, () async {
        final core = ref.read(coreProvider);
        if (core.now.me.kind.isComputer) {
          await core.run(RunSetup(setup));
        } else {
          await core.ask('setup', {'id': setup});
          if (context.mounted) say(context, 'Look at your computer: it asks you there.');
        }
      }),
      _ => () => context.push('/settings'),
    },
  );
}
