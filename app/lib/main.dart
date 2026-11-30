import 'package:hearth_app/home_page.dart';
import 'package:hearth_app/theme/hearth_theme.dart';
import 'package:material_ui/material_ui.dart';

void main() {
  runApp(const App());
}

class App extends StatelessWidget {
  const App({super.key});

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'Hearth',
      theme: hearthTheme(Brightness.light),
      darkTheme: hearthTheme(Brightness.dark),
      home: const HomePage(),
    );
  }
}
