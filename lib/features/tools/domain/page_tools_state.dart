/// State for Phase 2 page manipulation tools.
class PageToolsState {
  const PageToolsState({
    this.selectedPages = const <int>{},
    this.isBusy = false,
    this.statusMessage,
    this.errorMessage,
  });

  final Set<int> selectedPages;
  final bool isBusy;
  final String? statusMessage;
  final String? errorMessage;

  PageToolsState copyWith({
    Set<int>? selectedPages,
    bool? isBusy,
    String? statusMessage,
    bool clearStatus = false,
    String? errorMessage,
    bool clearError = false,
  }) {
    return PageToolsState(
      selectedPages: selectedPages ?? this.selectedPages,
      isBusy: isBusy ?? this.isBusy,
      statusMessage: clearStatus ? null : (statusMessage ?? this.statusMessage),
      errorMessage: clearError ? null : (errorMessage ?? this.errorMessage),
    );
  }
}
