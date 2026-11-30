import 'package:hearth_app/widgets/hearth_wordmark.dart';
import 'package:material_ui/material_ui.dart';

class HomePage extends StatelessWidget {
  const HomePage({super.key});

  @override
  Widget build(BuildContext context) {
    return Scaffold(appBar: AppBar(centerTitle: false, title: const HearthWordmark()));
  }
}
