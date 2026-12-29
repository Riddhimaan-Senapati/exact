/// The raw value of the symbol scale on both platforms, or zero for the platform's own.
func symbolScale(_ style: ExactSceneImageStyle?) -> UInt32 {
  (style?.symbol_rendering ?? 0) >> 3 & 3
}
