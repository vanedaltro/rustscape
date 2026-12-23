classdef gear_choice < int32
  % Gears of a small transmission
  enumeration
    reverse (-1)
    neutral (0)   % No torque
    first (1)
  end
  methods (Static)
    function names = displayText()
      names = containers.Map;
      names('reverse') = 'Backwards';
      names('neutral') = 'Idle';
    end
  end
end
